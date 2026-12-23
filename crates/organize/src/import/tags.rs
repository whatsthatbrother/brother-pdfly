//! The structure trees (tags, ISO 32000-2 §14.7) of the files Combine Files puts together: one
//! tree in the result, holding each file's under a common Document element, so a document
//! assembled from accessible parts stays accessible (upstream report #7025). Extract Pages and
//! Split keep the part of the tree that is on their pages, and Insert Pages from File puts it into
//! the tree of the document the pages go to.
//!
//! The elements are copied, not the source's parent tree: that is built again from the marked
//! content and objects the copied elements list, which numbers it without collisions.

use std::collections::{BTreeMap, BTreeSet};

use pdfcraft_cos::PdfString;

use super::{Copier, Dict, Document, HashMap, HashSet, Imported, ObjRef, Object, OrganizeError};

/// Most structure elements copied from one file, and how deep they nest: past either the file
/// counts as untagged.
const MAX_ELEMENTS: usize = 1_000_000;
const MAX_DEPTH: usize = 200;
/// The highest marked-content number a page's list in the parent tree is written for.
const MAX_MCID: usize = 100_000;

/// Lists longer than this are not looked through for empty elements (the blank cells of a row)
/// when it is known which elements are on the pages.
const MAX_EMPTY_SIBLINGS: usize = 1_000;

/// Text that stands for all of an element's content. An element that lost some of it to pages left
/// behind must not keep it: it would tell what those pages say.
const REPLACEMENTS: [&[u8]; 4] = [b"Alt", b"ActualText", b"E", b"T"];

/// The tags of the files added so far.
#[derive(Default)]
pub(super) struct Tags {
    /// The copied trees' top elements, their `/P` still to be set.
    top: Vec<ObjRef>,
    /// What the parent tree lists: for each page or form, its elements by marked-content number,
    /// and for each annotation or image, its element.
    marked: BTreeMap<(u32, u16), BTreeMap<usize, ObjRef>>,
    objects: BTreeMap<(u32, u16), ObjRef>,
    roles: Dict,
    classes: Dict,
    namespaces: Vec<Object>,
    ids: BTreeMap<Vec<u8>, ObjRef>,
    /// The first file's language.
    lang: Option<PdfString>,
    files: usize,
    tagged: usize,
}

/// One file's elements being copied.
struct Source<'a> {
    src: &'a Document,
    copier: Copier<'a>,
    seen: HashSet<ObjRef>,
    /// Copies of the elements that stay, for `/Ref`.
    copied: HashMap<ObjRef, ObjRef>,
    /// Elements that name others, and the names as the source has them.
    refs: Vec<(ObjRef, Object)>,
    /// Elements copied and taken back.
    gone: HashSet<ObjRef>,
    /// Every element made, to take back if the file's tree can't be copied.
    made: Vec<ObjRef>,
    /// Only some of the file's pages were copied.
    partial: bool,
    /// The elements with content on those pages and the ones above them, when known.
    reach: Option<HashSet<ObjRef>>,
    renamed_roles: HashMap<Vec<u8>, Vec<u8>>,
    renamed_classes: HashMap<Vec<u8>, Vec<u8>>,
    /// Put after each element's ID, when another file has one of them.
    id_suffix: Vec<u8>,
    marked: Vec<(ObjRef, usize, ObjRef)>,
    objects: Vec<(ObjRef, ObjRef)>,
    ids: Vec<(Vec<u8>, ObjRef)>,
}

/// What became of an element.
enum Kept {
    /// Copied, with content on the pages copied; whether some of its content was left behind.
    Full { element: ObjRef, lost: bool },
    /// Copied, and it had no content in the source either: an empty table cell.
    Empty(ObjRef),
    /// Left behind with its pages.
    Gone,
}

impl Tags {
    /// Take in the tags of `src`, whose pages `imported` brought into `dst`; `whole`: all of them.
    pub(super) fn add(&mut self, dst: &mut Document, src: &Document, imported: &Imported, whole: bool) -> Result<(), OrganizeError> {
        self.add_reached(dst, src, imported, whole, None)
    }

    /// [`Tags::add`], looking only at the elements among `reach` ([`Reach::of`]) and, in short
    /// lists, at the empty ones beside them: a file split into hundreds of parts isn't read whole
    /// for each.
    pub(super) fn add_reached(
        &mut self,
        dst: &mut Document,
        src: &Document,
        imported: &Imported,
        whole: bool,
        reach: Option<HashSet<ObjRef>>,
    ) -> Result<(), OrganizeError> {
        self.files = self.files.saturating_add(1);
        let catalog = src.root().and_then(|r| src.get(r).as_dict().cloned()).unwrap_or_default();
        let lang = catalog.get(b"Lang").and_then(|l| src.resolve(l).as_string().cloned()).filter(|l| !l.bytes.is_empty());
        // Copied forms still say where the source's parent tree lists them.
        for copy in imported.objects.values() {
            if dst.get(*copy).as_dict().is_some_and(|d| d.contains(b"StructParents") || d.contains(b"StructParent")) {
                dst.update_dict(*copy, |d| {
                    d.remove(b"StructParents");
                    d.remove(b"StructParent");
                })?;
            }
        }
        let root = catalog.get(b"StructTreeRoot").and_then(|r| src.dict(r));
        let marked = catalog.get(b"MarkInfo").and_then(|m| src.dict(m)).and_then(|m| m.get(b"Marked").cloned());
        let is_marked = marked.is_some_and(|m| matches!(*src.resolve(&m), Object::Bool(true)));
        let Some(root) = root else {
            self.lang_of(lang, dst, &[])?;
            return Ok(());
        };
        let map: HashMap<ObjRef, ObjRef> = imported.objects.iter().chain(&imported.page_map).map(|(a, b)| (*a, *b)).collect();
        let mut from = Source {
            src,
            copier: Copier::new(src, map, imported.page_map.clone()),
            seen: HashSet::new(),
            copied: HashMap::new(),
            refs: Vec::new(),
            gone: HashSet::new(),
            made: Vec::new(),
            partial: !whole,
            reach,
            renamed_roles: HashMap::new(),
            renamed_classes: HashMap::new(),
            id_suffix: Vec::new(),
            marked: Vec::new(),
            objects: Vec::new(),
            ids: Vec::new(),
        };
        let roles = root.get(b"RoleMap").and_then(|m| src.dict(m)).unwrap_or_default();
        let classes = root.get(b"ClassMap").and_then(|m| src.dict(m)).unwrap_or_default();
        let roles = Dict::from_iter(roles.iter().filter_map(|(k, v)| Some((k.clone(), Object::Name(src.resolve(v).as_name()?.to_vec())))));
        from.renamed_roles = renames(&self.roles, &roles);
        if !self.ids.is_empty() {
            from.id_suffix = format!("-{}", self.files).into_bytes();
        }
        // Classes are attribute objects, copied like any other.
        let mut copied_classes = Dict::new();
        for (k, v) in classes.iter() {
            copied_classes.set(k.clone(), from.copier.copy_value(dst, v, None)?);
        }
        from.renamed_classes = renames(&self.classes, &copied_classes);

        let kids = root.get(b"K").map(|k| src.resolve(k));
        let single = root.get(b"K").cloned();
        let list = match kids.as_deref() {
            Some(Object::Array(a)) => a.clone(),
            Some(_) => single.into_iter().collect(),
            None => Vec::new(),
        };
        let mut top = Vec::new();
        for kid in &list {
            match from.element(dst, kid, None, 0) {
                Ok(Kept::Full { element, .. }) => top.push(element),
                Ok(Kept::Empty(element)) => from.discard(dst, element, &[]),
                Ok(Kept::Gone) => {}
                // A tree too large or too deep to follow is left out, as every file's was before.
                Err(TooLarge) => {
                    from.made.iter().for_each(|r| dst.free(*r));
                    return self.lang_of(lang, dst, &[]);
                }
            }
        }
        from.ids.retain(|(_, element)| !from.gone.contains(element));
        let resolved: Vec<(ObjRef, Vec<Object>)> = from
            .refs
            .iter()
            .filter(|(element, _)| !from.gone.contains(element))
            .map(|(element, list)| {
                let list = src.resolve(list);
                let named = list.as_array().into_iter().flatten().filter_map(Object::as_ref);
                (*element, named.filter_map(|r| from.copied.get(&r)).filter(|r| !from.gone.contains(r)).map(|r| Object::Ref(*r)).collect())
            })
            .collect();
        for (element, named) in resolved.into_iter().filter(|(_, named)| !named.is_empty()) {
            dst.update_dict(element, |d| d.set(b"Ref".to_vec(), Object::Array(named.clone())))?;
        }
        if let Some(Object::Array(a)) = root.get(b"Namespaces").map(|n| (*src.resolve(n)).clone()) {
            for n in &a {
                self.namespaces.push(from.copier.copy_value(dst, n, None)?);
            }
        }
        for (k, v) in roles.iter() {
            let value = v.as_name().unwrap_or_default();
            self.roles.set(renamed(&from.renamed_roles, k), Object::Name(renamed(&from.renamed_roles, value)));
        }
        for (k, v) in copied_classes.iter() {
            self.classes.set(renamed(&from.renamed_classes, k), v.clone());
        }
        for (container, number, element) in from.marked {
            self.marked.entry((container.num, container.generation)).or_default().entry(number).or_insert(element);
        }
        for (object, element) in from.objects {
            self.objects.entry((object.num, object.generation)).or_insert(element);
        }
        for (id, element) in from.ids {
            self.ids.entry(id).or_insert(element);
        }
        // A page put in twice has its tags once: its second copy is untagged.
        let once = imported.page_map.values().collect::<HashSet<_>>().len() >= imported.pages.len();
        if is_marked && once && !top.is_empty() {
            self.tagged = self.tagged.saturating_add(1);
        }
        self.lang_of(lang, dst, &top)?;
        self.top.extend(top);
        Ok(())
    }

    /// The first file's language is the document's; another file's goes on its own `top` elements.
    fn lang_of(&mut self, lang: Option<PdfString>, dst: &mut Document, top: &[ObjRef]) -> Result<(), OrganizeError> {
        if self.files == 1 {
            self.lang = lang;
            return Ok(());
        }
        let Some(lang) = lang.filter(|l| self.lang.as_ref() != Some(l)) else { return Ok(()) };
        for element in top {
            dst.update_dict(*element, |d| {
                if !d.contains(b"Lang") {
                    d.set(b"Lang".to_vec(), Object::String(lang.clone()));
                }
            })?;
        }
        Ok(())
    }

    /// Write the tree into `dst`. The document is marked as tagged only when every file was.
    pub(super) fn finish(self, dst: &mut Document) -> Result<(), OrganizeError> {
        let Some(catalog) = dst.root().filter(|_| !self.top.is_empty()) else { return Ok(()) };
        let root = dst.add(Object::Null);
        let mut top = self.top;
        let mut above = root;
        if self.files > 1 {
            above = dst.add(Object::Null);
            let mut d = Dict::new();
            d.set(b"Type".to_vec(), Object::name("StructElem"));
            d.set(b"S".to_vec(), Object::name("Document"));
            d.set(b"P".to_vec(), Object::Ref(root));
            d.set(b"K".to_vec(), refs(&top));
            dst.set(above, Object::Dict(d));
        }
        for element in &top {
            dst.update_dict(*element, |d| d.set(b"P".to_vec(), Object::Ref(above)))?;
        }
        if above != root {
            top = vec![above];
        }

        let mut next = 0i64;
        let numbers = number(dst, &self.marked, &self.objects, &mut next)?;
        let mut parents = Dict::new();
        parents.set(b"Nums".to_vec(), Object::Array(numbers));
        let parents = dst.add(Object::Dict(parents));

        let mut d = Dict::new();
        d.set(b"Type".to_vec(), Object::name("StructTreeRoot"));
        d.set(b"K".to_vec(), refs(&top));
        d.set(b"ParentTree".to_vec(), Object::Ref(parents));
        d.set(b"ParentTreeNextKey".to_vec(), Object::Int(next));
        if !self.roles.is_empty() {
            d.set(b"RoleMap".to_vec(), Object::Dict(self.roles));
        }
        if !self.classes.is_empty() {
            d.set(b"ClassMap".to_vec(), Object::Dict(self.classes));
        }
        if !self.namespaces.is_empty() {
            d.set(b"Namespaces".to_vec(), Object::Array(self.namespaces));
        }
        if !self.ids.is_empty() {
            d.set(b"IDTree".to_vec(), id_tree(dst, &self.ids));
        }
        dst.set(root, Object::Dict(d));
        let all_tagged = self.tagged == self.files;
        dst.update_dict(catalog, |c| {
            c.set(b"StructTreeRoot".to_vec(), Object::Ref(root));
            if all_tagged {
                c.set(b"MarkInfo".to_vec(), Object::Dict(Dict::from_iter([(b"Marked".to_vec(), Object::Bool(true))])));
            }
            if let Some(lang) = &self.lang {
                c.set(b"Lang".to_vec(), Object::String(lang.clone()));
            }
        })?;
        Ok(())
    }
}

/// Give each page and form of `marked`, and each annotation of `objects`, its number from `next` on,
/// and return what the parent tree lists for them.
fn number(
    dst: &mut Document,
    marked: &BTreeMap<(u32, u16), BTreeMap<usize, ObjRef>>,
    objects: &BTreeMap<(u32, u16), ObjRef>,
    next: &mut i64,
) -> Result<Vec<Object>, OrganizeError> {
    let mut numbers = Vec::new();
    for ((num, generation), elements) in marked {
        let last = elements.keys().next_back().copied().unwrap_or_default();
        let list = (0..=last).map(|i| elements.get(&i).map_or(Object::Null, |r| Object::Ref(*r))).collect();
        let list = dst.add(Object::Array(list));
        dst.update_dict(ObjRef::new(*num, *generation), |d| d.set(b"StructParents".to_vec(), Object::Int(*next)))?;
        numbers.extend([Object::Int(*next), Object::Ref(list)]);
        *next = next.saturating_add(1);
    }
    for ((num, generation), element) in objects {
        dst.update_dict(ObjRef::new(*num, *generation), |d| d.set(b"StructParent".to_vec(), Object::Int(*next)))?;
        numbers.extend([Object::Int(*next), Object::Ref(*element)]);
        *next = next.saturating_add(1);
    }
    Ok(numbers)
}

/// The tree of element IDs, as one list.
fn id_tree(dst: &mut Document, ids: &BTreeMap<Vec<u8>, ObjRef>) -> Object {
    let names = ids.iter().flat_map(|(id, r)| [Object::String(PdfString::literal(id.clone())), Object::Ref(*r)]).collect();
    let mut tree = Dict::new();
    tree.set(b"Names".to_vec(), Object::Array(names));
    Object::Ref(dst.add(Object::Dict(tree)))
}

/// Insert Pages from File: the tags of the pages `imported` brought into the tagged document `dst` at
/// page `at`, put into its tree where those pages went. A document without tags stays so: marking
/// some of its pages would claim more for it than is there.
pub(super) fn insert(dst: &mut Document, src: &Document, imported: &Imported, at: usize) -> Result<(), OrganizeError> {
    let Some(catalog) = dst.root() else { return Ok(()) };
    let found = dst.get(catalog).as_dict().and_then(|c| c.get(b"StructTreeRoot").cloned());
    // A tree root held in the catalog itself isn't valid, and has no reference its elements could name.
    let Some(root) = found.as_ref().and_then(Object::as_ref) else { return Ok(()) };
    let Some(mut tree) = dst.get(root).as_dict().cloned() else { return Ok(()) };
    let ids = ids_of(dst, tree.get(b"IDTree"));
    // Its suffix tells the new IDs from those of files put in before.
    let used = |n: usize| ids.keys().any(|id| id.ends_with(format!("-{n}").as_bytes()));
    let files = (1..=ids.len().saturating_add(1)).find(|n| !used(n.saturating_add(1))).unwrap_or(1);
    let entry = |key: &[u8]| tree.get(key).and_then(|m| dst.dict(m)).unwrap_or_default();
    let lang = dst.get(catalog).as_dict().and_then(|c| c.get(b"Lang").cloned());
    let mut tags = Tags {
        roles: entry(b"RoleMap"),
        classes: entry(b"ClassMap"),
        ids,
        lang: lang.and_then(|l| dst.resolve(&l).as_string().cloned()),
        files,
        ..Tags::default()
    };
    let reach = Reach::of(src).map(|r| r.on(src, imported));
    tags.add_reached(dst, src, imported, false, reach)?;
    if tags.top.is_empty() {
        return Ok(());
    }

    let mut next = Reach::of(dst).and_then(|r| r.entries.keys().max().copied()).map_or(0, |n| n.saturating_add(1));
    next = next.max(tree.int(b"ParentTreeNextKey").unwrap_or(0));
    let first = next;
    let numbers = number(dst, &tags.marked, &tags.objects, &mut next)?;
    let mut parents = tree.get(b"ParentTree").and_then(|p| dst.dict(p)).unwrap_or_default();
    let kids = parents.get(b"Kids").and_then(|k| dst.resolve(k).as_array().cloned());
    match kids {
        // A tree of several nodes takes one more, with the highest numbers.
        Some(mut kids) => {
            let mut node = Dict::new();
            node.set(b"Limits".to_vec(), Object::Array(vec![Object::Int(first), Object::Int(next.saturating_sub(1))]));
            node.set(b"Nums".to_vec(), Object::Array(numbers));
            kids.push(Object::Ref(dst.add(Object::Dict(node))));
            parents.set(b"Kids".to_vec(), Object::Array(kids));
        }
        None => {
            let mut nums = parents.get(b"Nums").and_then(|n| dst.resolve(n).as_array().cloned()).unwrap_or_default();
            nums.extend(numbers);
            parents.set(b"Nums".to_vec(), Object::Array(nums));
        }
    }
    tree.set(b"ParentTree".to_vec(), Object::Ref(dst.add(Object::Dict(parents))));
    tree.set(b"ParentTreeNextKey".to_vec(), Object::Int(next));
    for (key, map) in [(&b"RoleMap"[..], tags.roles), (b"ClassMap", tags.classes)] {
        if !map.is_empty() {
            tree.set(key.to_vec(), Object::Dict(map));
        }
    }
    if !tags.namespaces.is_empty() {
        let mut namespaces = tree.get(b"Namespaces").and_then(|n| dst.resolve(n).as_array().cloned()).unwrap_or_default();
        namespaces.extend(tags.namespaces);
        tree.set(b"Namespaces".to_vec(), Object::Array(namespaces));
    }
    if !tags.ids.is_empty() {
        tree.set(b"IDTree".to_vec(), id_tree(dst, &tags.ids));
    }

    // Under the one element that holds the document, else beside its top elements.
    let list = |dst: &Document, d: &Dict| -> Vec<Object> {
        let Some(k) = d.get(b"K") else { return Vec::new() };
        match &*dst.resolve(k) {
            Object::Array(a) => a.clone(),
            Object::Null => Vec::new(),
            _ => vec![k.clone()],
        }
    };
    let top = list(dst, &tree);
    let document = match top.as_slice() {
        [one] => one.as_ref().filter(|r| dst.get(*r).as_dict().is_some_and(|d| d.name(b"S") == Some(b"Document"))),
        _ => None,
    };
    let above = document.unwrap_or(root);
    let mut kids = match document {
        Some(r) => dst.get(r).as_dict().map(|d| list(dst, d)).unwrap_or_default(),
        None => top,
    };
    // Before the first element that begins on a page after the new ones.
    let pages: HashMap<ObjRef, usize> = pdfcraft_model::pages(dst).iter().enumerate().map(|(i, p)| (p.obj, i)).collect();
    let after = at.saturating_add(imported.pages.len());
    let mut left = MAX_ELEMENTS;
    let place = kids.iter().position(|k| begins_on(dst, k, None, &pages, 0, &mut left).is_some_and(|p| p >= after)).unwrap_or(kids.len());
    kids.splice(place..place, tags.top.iter().map(|r| Object::Ref(*r)));
    for element in &tags.top {
        set_parent(dst, *element, above);
    }
    let kids = Object::Array(kids);
    match document {
        Some(r) => dst.update_dict(r, |d| d.set(b"K".to_vec(), kids.clone()))?,
        None => tree.set(b"K".to_vec(), kids),
    }
    dst.set(root, Object::Dict(tree));
    Ok(())
}

/// The first page an element, or content item, has something on.
fn begins_on(doc: &Document, item: &Object, page: Option<ObjRef>, pages: &HashMap<ObjRef, usize>, depth: usize, left: &mut usize) -> Option<usize> {
    *left = left.checked_sub(1)?;
    let item = doc.resolve(item);
    let number = |page: Option<ObjRef>| page.and_then(|p| pages.get(&p).copied());
    let d = match &*item {
        Object::Int(_) => return number(page),
        Object::Dict(d) if depth < MAX_DEPTH => d,
        _ => return None,
    };
    let page = d.reference(b"Pg").or(page);
    match d.get(b"K").map(|k| doc.resolve(k)) {
        Some(kids) => match &*kids {
            Object::Array(kids) => kids.iter().find_map(|k| begins_on(doc, k, page, pages, depth.saturating_add(1), left)),
            _ => begins_on(doc, d.get(b"K")?, page, pages, depth.saturating_add(1), left),
        },
        None if d.contains(b"MCID") || d.contains(b"Obj") => number(page),
        None => None,
    }
}

/// The element IDs the name tree `tree` lists.
fn ids_of(doc: &Document, tree: Option<&Object>) -> BTreeMap<Vec<u8>, ObjRef> {
    let mut out = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut pending: Vec<Object> = tree.into_iter().cloned().collect();
    while let Some(node) = pending.pop() {
        if node.as_ref().is_some_and(|r| !seen.insert(r)) || out.len() > MAX_ELEMENTS {
            continue;
        }
        let Some(node) = doc.dict(&node) else { continue };
        if let Some(names) = node.get(b"Names").map(|n| doc.resolve(n)) {
            for [id, element] in names.as_array().map_or(&[][..], |a| a.as_chunks::<2>().0) {
                if let (Some(id), Some(element)) = (doc.resolve(id).as_string(), element.as_ref()) {
                    out.insert(id.bytes.clone(), element);
                }
            }
        }
        if let Some(kids) = node.get(b"Kids").map(|k| doc.resolve(k)) {
            pending.extend(kids.as_array().into_iter().flatten().cloned());
        }
    }
    out
}

/// A file's parent tree, read once: which elements are on which page, form or annotation.
pub(super) struct Reach {
    entries: HashMap<i64, Object>,
}

impl Reach {
    /// `None` for a file without a parent tree to go by.
    pub(super) fn of(src: &Document) -> Option<Self> {
        let catalog = src.root().and_then(|r| src.get(r).as_dict().cloned())?;
        let root = src.dict(catalog.get(b"StructTreeRoot")?)?;
        let mut entries = HashMap::new();
        let mut seen = HashSet::new();
        let mut pending = vec![root.get(b"ParentTree")?.clone()];
        while let Some(node) = pending.pop() {
            if node.as_ref().is_some_and(|r| !seen.insert(r)) || entries.len() > MAX_ELEMENTS {
                continue;
            }
            let Some(node) = src.dict(&node) else { continue };
            if let Some(nums) = node.get(b"Nums").map(|n| src.resolve(n)) {
                for pair in nums.as_array().map_or(&[][..], |a| a.as_chunks::<2>().0) {
                    if let Some(key) = pair[0].as_int() {
                        entries.entry(key).or_insert_with(|| pair[1].clone());
                    }
                }
            }
            if let Some(kids) = node.get(b"Kids").map(|k| src.resolve(k)) {
                pending.extend(kids.as_array().into_iter().flatten().cloned());
            }
        }
        (!entries.is_empty()).then_some(Self { entries })
    }

    /// The elements with content on the pages, forms and annotations `imported` copied, and every
    /// element above one.
    pub(super) fn on(&self, src: &Document, imported: &Imported) -> HashSet<ObjRef> {
        let mut out = HashSet::new();
        for r in imported.page_map.keys().chain(imported.objects.keys()) {
            let object = src.get(*r);
            let Some(d) = object.as_dict() else { continue };
            for key in [&b"StructParents"[..], b"StructParent"] {
                let Some(entry) = d.int(key).and_then(|n| self.entries.get(&n)) else { continue };
                let mut elements: Vec<ObjRef> = entry.as_ref().into_iter().collect();
                if let Some(list) = src.resolve(entry).as_array() {
                    elements = list.iter().filter_map(Object::as_ref).collect();
                }
                for element in elements {
                    let mut at = Some(element);
                    // Up the tree until an element met before, with all above it.
                    while let Some(r) = at.filter(|r| out.insert(*r)) {
                        at = src.get(r).as_dict().and_then(|d| d.reference(b"P"));
                    }
                }
            }
        }
        out
    }
}

/// The tree has more elements, or nests them deeper, than is followed.
struct TooLarge;

impl Source<'_> {
    /// Copy the element `o` of the tree, under an element whose page is `page` (of the source).
    fn element(&mut self, dst: &mut Document, o: &Object, page: Option<ObjRef>, depth: usize) -> Result<Kept, TooLarge> {
        if depth > MAX_DEPTH || self.made.len() >= MAX_ELEMENTS {
            return Err(TooLarge);
        }
        let reference = o.as_ref();
        // An element listed twice, or above itself, is copied where it is met first.
        if reference.is_some_and(|r| !self.seen.insert(r)) {
            return Ok(Kept::Gone);
        }
        let held = self.src.resolve(o);
        let Some(d) = held.as_dict() else { return Ok(Kept::Gone) };
        let own_page = d.reference(b"Pg").or(page);
        let new = dst.add(Object::Null);
        self.made.push(new);

        let kids = d.get(b"K").map(|k| (k, self.src.resolve(k)));
        let list: &[Object] = match &kids {
            Some((_, list)) if list.as_array().is_some() => list.as_array().map_or(&[], Vec::as_slice),
            Some((one, _)) => std::slice::from_ref(*one),
            None => &[],
        };
        let mut out: Vec<Object> = Vec::with_capacity(list.len());
        let (mut full, mut lost) = (false, false);
        for kid in list {
            if list.len() > MAX_EMPTY_SIBLINGS && self.reach.as_ref().is_some_and(|known| kid.as_ref().is_some_and(|r| !known.contains(&r))) {
                lost = true;
                continue;
            }
            let resolved = self.src.resolve(kid);
            let kept = match &*resolved {
                Object::Int(n) => self.content(*n, own_page, None, new).then_some(Object::Int(*n)),
                // An element says what it is (`/S`); some writers leave out the others' `/Type`.
                Object::Dict(k) if k.name(b"Type") == Some(b"MCR") || (k.contains(b"MCID") && !k.contains(b"S")) => {
                    self.marked_content(k, own_page, new)
                }
                Object::Dict(k) if k.name(b"Type") == Some(b"OBJR") || (k.contains(b"Obj") && !k.contains(b"S")) => self.object(k, new),
                // Not on these pages, unless it is on none.
                Object::Dict(k) if k.contains(b"K") && self.reach.as_ref().is_some_and(|known| kid.as_ref().is_some_and(|r| !known.contains(&r))) => {
                    None
                }
                Object::Dict(_) => match self.element(dst, kid, own_page, depth + 1)? {
                    Kept::Full { element, lost: below } => {
                        lost |= below;
                        set_parent(dst, element, new);
                        Some(Object::Ref(element))
                    }
                    // Says nothing of whether this element is on the pages copied.
                    Kept::Empty(element) => {
                        set_parent(dst, element, new);
                        out.push(Object::Ref(element));
                        continue;
                    }
                    Kept::Gone => None,
                },
                _ => None,
            };
            match kept {
                Some(kid) => {
                    full = true;
                    out.push(kid);
                }
                None => lost = true,
            }
        }
        if self.partial && !full && lost {
            self.discard(dst, new, &out);
            return Ok(Kept::Gone);
        }
        let mut copied = self.attributes(dst, d, own_page, lost && self.partial).map_err(|_| TooLarge)?;
        if !out.is_empty() {
            copied.set(b"K".to_vec(), if out.len() == 1 { out.remove(0) } else { Object::Array(out) });
        }
        if let Some(Object::String(id)) = d.get(b"ID").map(|i| (*self.src.resolve(i)).clone()) {
            let id = self.id(&id.bytes);
            self.ids.push((id.clone(), new));
            copied.set(b"ID".to_vec(), Object::String(PdfString::literal(id)));
        }
        dst.set(new, Object::Dict(copied));
        if let Some(r) = reference {
            self.copied.insert(r, new);
        }
        if let Some(list) = d.get(b"Ref") {
            self.refs.push((new, list.clone()));
        }
        Ok(if full || !self.partial { Kept::Full { element: new, lost } } else { Kept::Empty(new) })
    }

    /// Take back the element `element` and the empty ones `kids` copied below it.
    fn discard(&mut self, dst: &mut Document, element: ObjRef, kids: &[Object]) {
        let mut pending: Vec<ObjRef> = kids.iter().filter_map(Object::as_ref).collect();
        self.gone.insert(element);
        dst.free(element);
        while let Some(r) = pending.pop() {
            if let Some(k) = dst.get(r).as_dict().and_then(|d| d.get(b"K")) {
                match k {
                    Object::Array(a) => pending.extend(a.iter().filter_map(Object::as_ref)),
                    one => pending.extend(one.as_ref()),
                }
            }
            self.gone.insert(r);
            dst.free(r);
        }
    }

    /// Everything of the element `d` but its place in the tree and its content.
    fn attributes(&mut self, dst: &mut Document, d: &Dict, page: Option<ObjRef>, incomplete: bool) -> Result<Dict, OrganizeError> {
        let mut out = Dict::new();
        out.set(b"Type".to_vec(), Object::name("StructElem"));
        if let Some(s) = d.get(b"S").and_then(|s| self.src.resolve(s).as_name().map(<[u8]>::to_vec)) {
            // A name in a namespace of its own is not one the role map speaks of.
            let s = if d.contains(b"NS") { s } else { renamed(&self.renamed_roles, &s) };
            out.set(b"S".to_vec(), Object::Name(s));
        }
        if let Some(page) = page.and_then(|p| self.copier.pages.get(&p)) {
            out.set(b"Pg".to_vec(), Object::Ref(*page));
        }
        for key in [&b"Lang"[..], b"R", b"Phoneme", b"PhoneticAlphabet"].into_iter().chain(REPLACEMENTS) {
            if incomplete && REPLACEMENTS.contains(&key) {
                continue;
            }
            match d.get(key).map(|v| (*self.src.resolve(v)).clone()) {
                Some(v @ (Object::String(_) | Object::Name(_) | Object::Int(_))) => out.set(key.to_vec(), v),
                _ => continue,
            };
        }
        for key in [&b"A"[..], b"AF", b"NS"] {
            if let Some(v) = d.get(key) {
                // Attributes name cells by their IDs, which may be new: a copy of this element's own.
                let v = if key == b"A" { (*self.src.resolve(v)).clone() } else { v.clone() };
                let mut v = self.copier.copy_value(dst, &v, None)?;
                if key == b"A" && !self.id_suffix.is_empty() {
                    v = self.headers(dst, v);
                }
                out.set(key.to_vec(), v);
            }
        }
        if let Some(c) = d.get(b"C") {
            let rename = |o: &Object| match o {
                Object::Name(n) => Object::Name(renamed(&self.renamed_classes, n)),
                other => other.clone(),
            };
            match &*self.src.resolve(c) {
                Object::Array(a) => out.set(b"C".to_vec(), Object::Array(a.iter().map(|o| rename(&self.src.resolve(o))).collect())),
                o @ Object::Name(_) => out.set(b"C".to_vec(), rename(o)),
                _ => {}
            }
        }
        Ok(out)
    }

    fn id(&self, id: &[u8]) -> Vec<u8> {
        [id, &self.id_suffix].concat()
    }

    /// The attributes `v` (one object or an array of them) with the cell IDs in `/Headers` as the
    /// copied cells have them. Attribute objects given by reference are written in place.
    fn headers(&self, dst: &Document, v: Object) -> Object {
        let one = |o: Object| {
            let held = dst.resolve(&o);
            let Some(list) = held.as_dict().and_then(|d| d.get(b"Headers")).map(|h| dst.resolve(h)) else { return o };
            let Some(list) = list.as_array() else { return o };
            let ids = list.iter().map(|id| match id {
                Object::String(s) => Object::String(PdfString::literal(self.id(&s.bytes))),
                other => other.clone(),
            });
            let mut d = held.as_dict().cloned().unwrap_or_default();
            d.set(b"Headers".to_vec(), Object::Array(ids.collect()));
            Object::Dict(d)
        };
        match v {
            Object::Array(a) => Object::Array(a.into_iter().map(one).collect()),
            other => one(other),
        }
    }

    /// Note marked content `number` of `page` (or of the copied form `form`) as `element`'s, when it
    /// is on a page copied.
    fn content(&mut self, number: i64, page: Option<ObjRef>, form: Option<ObjRef>, element: ObjRef) -> bool {
        let Some(page) = page.and_then(|p| self.copier.pages.get(&p)).copied() else { return false };
        let Some(number) = usize::try_from(number).ok().filter(|n| *n <= MAX_MCID) else { return false };
        self.marked.push((form.unwrap_or(page), number, element));
        true
    }

    /// The marked-content reference `d`, naming the copies.
    fn marked_content(&mut self, d: &Dict, page: Option<ObjRef>, element: ObjRef) -> Option<Object> {
        let number = d.get(b"MCID").and_then(|n| self.src.resolve(n).as_int())?;
        let page = d.reference(b"Pg").or(page);
        let form = match d.reference(b"Stm") {
            Some(form) => Some(*self.copier.map.get(&form)?),
            None => None,
        };
        if !self.content(number, page, form, element) {
            return None;
        }
        let mut out = Dict::new();
        out.set(b"Type".to_vec(), Object::name("MCR"));
        out.set(b"Pg".to_vec(), Object::Ref(*self.copier.pages.get(&page?)?));
        out.set(b"MCID".to_vec(), Object::Int(number));
        if let Some(form) = form {
            out.set(b"Stm".to_vec(), Object::Ref(form));
        }
        Some(Object::Dict(out))
    }

    /// The object reference `d` (an annotation or image that is an element's content), naming the
    /// copy.
    fn object(&mut self, d: &Dict, element: ObjRef) -> Option<Object> {
        let object = *self.copier.map.get(&d.reference(b"Obj")?)?;
        self.objects.push((object, element));
        let mut out = Dict::new();
        out.set(b"Type".to_vec(), Object::name("OBJR"));
        out.set(b"Obj".to_vec(), Object::Ref(object));
        if let Some(page) = d.reference(b"Pg").and_then(|p| self.copier.pages.get(&p)) {
            out.set(b"Pg".to_vec(), Object::Ref(*page));
        }
        Some(Object::Dict(out))
    }
}

fn set_parent(dst: &mut Document, element: ObjRef, parent: ObjRef) {
    let mut d = dst.get(element).as_dict().cloned().unwrap_or_default();
    d.set(b"P".to_vec(), Object::Ref(parent));
    dst.set(element, Object::Dict(d));
}

fn refs(list: &[ObjRef]) -> Object {
    match list {
        [one] => Object::Ref(*one),
        many => Object::Array(many.iter().map(|r| Object::Ref(*r)).collect()),
    }
}

/// New names for the entries of `theirs` that `ours` has with another meaning.
fn renames(ours: &Dict, theirs: &Dict) -> HashMap<Vec<u8>, Vec<u8>> {
    let mut taken: BTreeSet<Vec<u8>> = ours.iter().chain(theirs.iter()).map(|(k, _)| k.clone()).collect();
    let mut out = HashMap::new();
    for (name, value) in theirs.iter() {
        if ours.get(name).is_none_or(|v| v == value) {
            continue;
        }
        // One of the first `taken.len() + 1` numbers is free.
        let free = (2..=taken.len().saturating_add(2)).map(|n| [name.as_slice(), format!("-{n}").as_bytes()].concat()).find(|n| !taken.contains(n));
        if let Some(free) = free {
            taken.insert(free.clone());
            out.insert(name.clone(), free);
        }
    }
    out
}

fn renamed(renames: &HashMap<Vec<u8>, Vec<u8>>, name: &[u8]) -> Vec<u8> {
    renames.get(name).cloned().unwrap_or_else(|| name.to_vec())
}

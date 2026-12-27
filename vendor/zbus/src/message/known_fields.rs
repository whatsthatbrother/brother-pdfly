//! Brother Pdfly patch: the header fields of a message that this version knows (RUSTSEC-2026-0724).
//!
//! The D-Bus specification asks to ignore a field whose code is not known. Such a field is passed
//! over by its size alone: its value may hold anything, a file descriptor that didn't come along
//! included, and none of that is a reason to stop reading from the bus.

use zvariant::{Endian, Signature, serialized::Data, signature::Fields as Members};

use super::FieldCode;
use crate::{Error, Result};

/// Variants inside variants, as deep as the specification allows.
const MAX_DEPTH: usize = 64;

/// The fields with a known code in `data`, which starts at the length of the header's field array.
/// Each part is a whole field: its code and its value.
pub(crate) fn known_fields<'b, 'f>(data: &Data<'b, 'f>) -> Result<Vec<Data<'b, 'f>>> {
    let mut cursor = Cursor {
        bytes: data.bytes(),
        base: data.context().position(),
        pos: 0,
        endian: data.context().endian(),
    };
    let len = cursor.u32()? as usize;
    cursor.align(8)?;
    let end = cursor.pos.checked_add(len).ok_or(Error::InvalidField)?;
    cursor.bytes = cursor.bytes.get(..end).ok_or(Error::InvalidField)?;

    let mut known = Vec::new();
    while cursor.pos < end {
        cursor.align(8)?;
        let start = cursor.pos;
        let code = FieldCode::known(cursor.u8()?)?;
        cursor.skip_variant(0)?;
        if code.is_some() {
            known.push(data.slice(start..cursor.pos));
        }
    }

    Ok(known)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    /// Where `bytes` starts in the message, which alignment counts from.
    base: usize,
    pos: usize,
    endian: Endian,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(len).ok_or(Error::InvalidField)?;
        let taken = self.bytes.get(self.pos..end).ok_or(Error::InvalidField)?;
        self.pos = end;

        Ok(taken)
    }

    fn align(&mut self, to: usize) -> Result<()> {
        let at = self.base + self.pos;
        self.take(at.next_multiple_of(to) - at).map(drop)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        self.align(4)?;

        Ok(self.endian.read_u32(self.take(4)?))
    }

    fn skip_variant(&mut self, depth: usize) -> Result<()> {
        if depth >= MAX_DEPTH {
            return Err(Error::InvalidField);
        }
        let len = self.u8()?;
        let signature = self.take(usize::from(len))?;
        self.take(1)?;
        let parsed = Signature::try_from(signature).map_err(zvariant::Error::from)?;
        // Several types in a row read as a structure too, but a variant holds a single one.
        if matches!(parsed, Signature::Structure(_)) && !signature.starts_with(b"(") {
            return Err(Error::InvalidField);
        }

        self.skip(&parsed, depth)
    }

    fn skip(&mut self, signature: &Signature, depth: usize) -> Result<()> {
        match signature {
            Signature::Variant => return self.skip_variant(depth + 1),
            Signature::Signature => {
                let len = self.u8()?;
                self.take(usize::from(len) + 1)?;
            }
            Signature::Str | Signature::ObjectPath => {
                let len = self.u32()? as usize;
                self.take(len)?;
                self.take(1)?;
            }
            Signature::Array(child) => {
                let len = self.u32()? as usize;
                self.align(alignment(child.signature())?)?;
                self.take(len)?;
            }
            Signature::Dict { .. } => {
                let len = self.u32()? as usize;
                self.align(8)?;
                self.take(len)?;
            }
            Signature::Structure(members) => {
                self.align(8)?;
                match members {
                    Members::Static { fields } => {
                        for member in *fields {
                            self.skip(member, depth)?;
                        }
                    }
                    Members::Dynamic { fields } => {
                        for member in fields.iter() {
                            self.skip(member, depth)?;
                        }
                    }
                }
            }
            // A number is as long as its alignment.
            number => {
                let size = alignment(number)?;
                self.align(size)?;
                self.take(size)?;
            }
        }

        Ok(())
    }
}

fn alignment(signature: &Signature) -> Result<usize> {
    Ok(match signature {
        Signature::U8 | Signature::Signature | Signature::Variant => 1,
        Signature::I16 | Signature::U16 => 2,
        Signature::Bool
        | Signature::I32
        | Signature::U32
        | Signature::Str
        | Signature::ObjectPath
        | Signature::Array(_)
        | Signature::Dict { .. } => 4,
        #[cfg(unix)]
        Signature::Fd => 4,
        Signature::I64 | Signature::U64 | Signature::F64 | Signature::Structure(_) => 8,
        // Not in D-Bus messages.
        _ => return Err(Error::InvalidField),
    })
}

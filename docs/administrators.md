# Settings for administrators

An administrator can fix some settings for everybody who uses a computer. Put a file named `policy.json` in one of these places:

- the folder of the installed program, for example `C:\Program Files\Brother Pdfly\policy.json`
- `/etc/brother-pdfly/policy.json` on Linux and macOS (read first)

```json
{
  "javascript": false,
  "updates": false,
  "safe_view": "internet",
  "web_links": true
}
```

| Name | Values | What it fixes |
| --- | --- | --- |
| `javascript` | `true`, `false` | whether scripts in documents run |
| `updates` | `true`, `false` | `false`: Brother Pdfly never looks for updates; you install them |
| `safe_view` | `"off"`, `"internet"`, `"all"` | which files open in safe view |
| `web_links` | `true`, `false` | whether web and email links in documents open, and forms can be sent |

Leave a name out and people choose for themselves. A setting you fix shows in Preferences as "Set by your administrator" and can't be changed
there or with a launch option. The file is read when the program starts.

A name or value Brother Pdfly doesn't know makes it refuse the whole file and say so at start, so a misspelt rule isn't mistaken for one that
holds. Test the file on one computer first.

**What it can't do:** it is not registry or Group Policy (deploy the file with your tool, or a Group Policy file preference). It holds only
where people can't write to the folder; a copy a person installed for themselves, or a portable one, is theirs to change. It doesn't reach the
command line program (`brother-pdfly-cli`).

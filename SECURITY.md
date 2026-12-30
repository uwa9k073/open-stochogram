# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.2.x` | yes |
| `0.1.x` and earlier | no |

## Reporting a Vulnerability

Please **do not create a public issue** for a vulnerability. Report it privately
through GitHub Security Advisories:

<https://github.com/uwa9k073/open-stochogram/security/advisories/new>

Please include:

- the Open Stochogram version, operating system, and installation/build method;
- a minimal input file or reproduction steps;
- the expected and actual behavior;
- an impact assessment (for example, denial of service, reading/writing outside
  the expected path, or file corruption).

We will make a reasonable effort to acknowledge your report and provide an
update on next steps. Please do not disclose details publicly before a fix is
released. After a fix, we may credit the reporter if they wish.

## Scope

The project treats the following as potentially untrusted input:

- `.stochogram`, `.json`, `.yaml`/`.yml`, `.xml` (MS Project XML), and
  ProjectLibre `.pod` files. Parsers should reject malformed data without
  panicking, consuming excessive memory, or modifying the source file;
- paths supplied through the CLI and open/save dialogs, including atomic writes
  and temporary files;
- data stored in the recent-projects list.

Where possible, report vulnerabilities in third-party dependencies (GPUI,
`wgpu`, `serde`, `quick-xml`, `roxmltree`, etc.) to their maintainers, and to us
if they affect Open Stochogram. The Java version of ProjectLibre is not part of
this repository and is not supported here.

## Disclosure

We follow coordinated disclosure: a fix and release are prepared before details
are published. The advisory will identify affected versions and recommended
actions for users.

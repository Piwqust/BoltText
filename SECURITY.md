# Security

BoltText opens files that come from strangers and keeps the texts you have not saved yet. Anything that turns one of these
against you is a security problem:

- a document that starts a program, runs a script, or reads or sends another file when it is opened, looked at, clicked or
  exported;
- a document that makes the program write outside of where you save;
- an exported page that runs a script the document brought along;
- unsaved texts or settings that others on the same computer can read;
- text that leaves the computer in any way you did not ask for;
- an update that is taken although it was not signed with the key of BoltText.

A file that only makes BoltText crash or hang is a bug: an ordinary [issue](../../issues/new/choose) is right for it, unless
the crash loses what was written.

## Reporting

Please do not open a public issue. Use **Security → Report a vulnerability** in this repository: the report is seen by the
maintainer only. Say which version and which system, and attach the file if there is one.

You will get an answer within seven days. The fix comes out as a new release, with your name in the notes if you like.

## Versions

Only the latest release is looked after.

# Security

Please do **not** open a public issue for a security problem. Use *Report a vulnerability* on the Security tab of this repository. Say which version you use and how to repeat the problem.

## What counts

- a Zurvan program that reads or writes memory it should not, or an answer that differs between the two engines
- a way around `needs`, around the escaping in `El` and `Html`, or around the values in `Sql`
- anything in `zurvan update`, `zurvan deploy` or the web server that lets somebody else in

## How updates are protected

`zurvan update` accepts a file only when a list signed with the owner's offline key (Ed25519) names its SHA-256 sum. The public keys are inside the program. A release on GitHub alone, without that signature, is refused; so are older versions.

## State

Zurvan is young and has not been reviewed by an outside security team. Do not put it in front of data you cannot afford to lose.

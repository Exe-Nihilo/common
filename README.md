# common

Libraries that Sanctum, Satchel, Script and Codex share. They have to be in a
folder next to this one. Written without any third-party libraries.

    icon      draws a program's icon while it is built (Satchel, Script)
    kit       drawing, glass, pop-up notices, Windows calls, file operations (all but Codex)
    theme     reads, writes and watches the master theme
    update    gets new versions of a program from its releases on GitHub

    cargo test

## Updates

Programs use `Updates`, which looks once a day and tells what to show. A program
asks `https://github.com/<repo>/releases/latest` for `update.txt`. That
names a version and the checksum of the program, and is signed. Only if the
signature fits the key built into the program, the version is newer and the
checksum is right, the new program takes the place of the old one. Windows that are
open go on with the version they have; the next start is the new one. Drafts and
pre-releases don't count.

Make the key once, and keep it off GitHub and outside of any repository:

    cargo run -p update --bin sign -- new <key file>

It prints the public key, which goes into the program. Whoever has the key file can
send updates to everyone, and without it nobody can, so keep a copy somewhere safe.

For each release: raise the version in the program's `Cargo.toml`, build it, then

    cargo run -p update --bin sign -- <key file> <program.exe> <version>

and upload the program and `update.txt` to a release with the tag `v<version>`. The
version has to be the one in `Cargo.toml`, or the program offers itself forever.

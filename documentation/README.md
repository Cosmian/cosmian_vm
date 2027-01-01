# TL;DR

The main documentation of the KMS is in [docs/index.md](./docs/index.md)

## Rendering the documentation

This documentation is built with [mdBook](https://rust-lang.github.io/mdBook/)
(the previous MkDocs setup has been removed).

Install the toolchain:

```sh
sh theme/scripts/setup-mdbook.sh   # pinned mdbook and mdbook-mermaid (run `git submodule update --init theme` first)
```

The mdBook `src/` is generated from `docs/` (which uses MkDocs-flavoured
Markdown) by the converter in the `public_documentation` repository. To render
this module standalone:

```sh
python3 <public_documentation>/migration/build_standalone.py .
mdbook serve     # live preview; static output is written to book/
```

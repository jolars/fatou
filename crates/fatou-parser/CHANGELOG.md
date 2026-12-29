# Changelog

## [1.0.2](https://github.com/jolars/fatou/compare/fatou-parser-v1.0.1...fatou-parser-v1.0.2) (2026-12-29)

### Bug Fixes

- **parser:** accept multiline module names in the refreshed oracle ([`bb38ee9`](https://github.com/jolars/fatou/commit/bb38ee9d1489ac15bdef11e1390c24a3f8453a31)), closes [#209](https://github.com/jolars/fatou/issues/209)
- **parser:** match JuliaSyntax on coefficients, macros and recovery ([`41adf6a`](https://github.com/jolars/fatou/commit/41adf6a463f63b97757240cd434d51c80aad0daf))

## [1.0.1](https://github.com/jolars/fatou/compare/fatou-parser-v1.0.0...fatou-parser-v1.0.1) (2026-12-18)

### Other changes

- **parser:** refresh development JuliaSyntax oracle (#186) ([`581c30b`](https://github.com/jolars/fatou/commit/581c30bfa8e61f264de543494e0e221f891caf17))

## [1.0.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.10.1...fatou-parser-v1.0.0) (2026-12-09)

### Breaking changes

- **parser:** make parse options non-exhaustive ([`7754e79`](https://github.com/jolars/fatou/commit/7754e79f88d415bd0b6a4abcb4116055ba6d67d7))
- **parser:** keep diagnostic kinds private ([`0665846`](https://github.com/jolars/fatou/commit/0665846d6bdc4c5df115fb44e7ba70d23e04e0a6))
- **parser:** reject stale single-edit reparses ([`05519c1`](https://github.com/jolars/fatou/commit/05519c14b68ae211ed3104fec652187e5f24e7b8))
- **parser:** make syntax enums extensible ([`83d0fdc`](https://github.com/jolars/fatou/commit/83d0fdcbd11ab7fa362514dd38baa3c55b6047d0))

### Features

- **parser:** add a constructor for parse options ([`16f4f6c`](https://github.com/jolars/fatou/commit/16f4f6ccab2487ac893cfa66862dc75ddb153aa7))

### Bug Fixes

- **parser:** make parse options non-exhaustive ([`7754e79`](https://github.com/jolars/fatou/commit/7754e79f88d415bd0b6a4abcb4116055ba6d67d7))
- **parser:** keep diagnostic kinds private ([`0665846`](https://github.com/jolars/fatou/commit/0665846d6bdc4c5df115fb44e7ba70d23e04e0a6))
- **parser:** reject stale single-edit reparses ([`05519c1`](https://github.com/jolars/fatou/commit/05519c14b68ae211ed3104fec652187e5f24e7b8))

## [0.10.1](https://github.com/jolars/fatou/compare/fatou-parser-v0.10.0...fatou-parser-v0.10.1) (2026-11-30)

### Bug Fixes

- **parser:** allow juxtaposition after broadcast calls ([`f70d8c0`](https://github.com/jolars/fatou/commit/f70d8c0056dff0aaada882d78f39ade1f0da12d8)), fixes [#152](https://github.com/jolars/fatou/issues/152)
- **parser:** parse import commas after block comments ([`2c78bc1`](https://github.com/jolars/fatou/commit/2c78bc1baf8b395e63ab06fc87c7bfff53e23e07))

### Performance Improvements

- **parser:** reduce copies when decoding docstrings ([`33c8107`](https://github.com/jolars/fatou/commit/33c81074659dd4b7ca033a4b8416ccb7b30107f2))

## [0.10.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.9.0...fatou-parser-v0.10.0) (2026-11-18)

### Breaking changes

- **parser:** expose Julia 1.14 syntax through typed AST ([`054e4ea`](https://github.com/jolars/fatou/commit/054e4ea277c3632b97e5622469691ad96154ca96))
- **parser:** project JuliaSyntax 2 oracle encodings ([`5792f7d`](https://github.com/jolars/fatou/commit/5792f7d5cae2efa6b30fffb5a64e5d4d7c0e5e75))

### Features

- support Julia syntax editions ([`ab70875`](https://github.com/jolars/fatou/commit/ab708758b22519dd6ab7f3d940132cb277c27f6b))
- **parser:** expose Julia 1.14 syntax through typed AST ([`054e4ea`](https://github.com/jolars/fatou/commit/054e4ea277c3632b97e5622469691ad96154ca96))
- **parser:** support Unicode 18 identifiers and suffixes ([`54b8857`](https://github.com/jolars/fatou/commit/54b8857b0f461d61bace26a5c2a282606cca1467))
- **parser:** preserve `return` operand context ([`c13116f`](https://github.com/jolars/fatou/commit/c13116fa62822da1692b131d0ff56ef0dc917194))
- **parser:** support parenthesized multiline macros ([`be529cb`](https://github.com/jolars/fatou/commit/be529cb4cf43406652ddfd1ecf958aea9e4f2dda))
- **parser:** project JuliaSyntax 2 oracle encodings ([`5792f7d`](https://github.com/jolars/fatou/commit/5792f7d5cae2efa6b30fffb5a64e5d4d7c0e5e75))
- **parser:** parse dotted wrapping operators ([`7e1a38a`](https://github.com/jolars/fatou/commit/7e1a38a0cdcd82f6264ae746e1cc51ac8f63bafe))

### Bug Fixes

- **parser:** stop macro arguments at newlines ([`9630fe8`](https://github.com/jolars/fatou/commit/9630fe8971a06b46c2110657832fa49e65d70f34))
- **parser:** recover labeled keyword tails ([`4902dde`](https://github.com/jolars/fatou/commit/4902dde862a9ec188e402f67a461e60524e080a1))

## [0.9.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.8.2...fatou-parser-v0.9.0) (2026-10-29)

### Features

- **parser:** parse fences inside admonitions ([`0312cb9`](https://github.com/jolars/fatou/commit/0312cb98120533a20630c1186ddda3c3f3a3db10))
- **parser:** parse wrapped Markdown inline content ([`27f1b89`](https://github.com/jolars/fatou/commit/27f1b8950666bcd2ce99833072293e7a1b2adb26))

### Bug Fixes

- **parser:** parse fenced code in Markdown lists ([`43e0b5e`](https://github.com/jolars/fatou/commit/43e0b5e137fe2a69d3f19f18ac9463437d48895d))

## [0.8.2](https://github.com/jolars/fatou/compare/fatou-parser-v0.8.1...fatou-parser-v0.8.2) (2026-10-20)

### Bug Fixes

- **parser:** accept spaces after standalone colons ([`459d342`](https://github.com/jolars/fatou/commit/459d3425b93e4833e433cac1b3954169f03a0cf5))

### Performance Improvements

- **parser:** reuse verified single edits ([`f3c2f84`](https://github.com/jolars/fatou/commit/f3c2f84b0da50015585f87013456eef910c38fcc))
- **parser:** reparse nested block statements ([`1692de7`](https://github.com/jolars/fatou/commit/1692de78c4802708468fce23b5392d6ff6322924))

## [0.8.1](https://github.com/jolars/fatou/compare/fatou-parser-v0.8.0...fatou-parser-v0.8.1) (2026-09-29)

### Bug Fixes
- **parser:** parse radical juxtaposition ([`389213e`](https://github.com/jolars/fatou/commit/389213eedd6115fc3d1aba11a6a06aaadd5d4e5f))
- **parser:** handle macro loops and split declarations ([`5695c7c`](https://github.com/jolars/fatou/commit/5695c7c5ebee67645add2c0e10da55104172ebff)), fixes [#113](https://github.com/jolars/fatou/issues/113)

## [0.8.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.7.0...fatou-parser-v0.8.0) (2026-09-15)

### Breaking changes
- **parser:** support Julia 1.13 syntax ([`44d2dfe`](https://github.com/jolars/fatou/commit/44d2dfeb91b0b7071047dfc370dc03777f792732))

### Features
- **parser:** support Julia 1.13 syntax ([`44d2dfe`](https://github.com/jolars/fatou/commit/44d2dfeb91b0b7071047dfc370dc03777f792732))

### Bug Fixes
- **parser:** recover `break` and `continue` tuples ([`77d1dbc`](https://github.com/jolars/fatou/commit/77d1dbcb84da14cb1daa3d6e5db8eb395270a0e3))

## [0.7.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.6.0...fatou-parser-v0.7.0) (2026-09-10)

### Features
- **cli:** add safe formatting mode ([`150ea3d`](https://github.com/jolars/fatou/commit/150ea3df9a3b5847138256b76cef7245445cf984)), closes [#93](https://github.com/jolars/fatou/issues/93)

## [0.6.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.5.0...fatou-parser-v0.6.0) (2026-08-27)

### Features
- **parser:** expose heading anchor slugs ([`8a36261`](https://github.com/jolars/fatou/commit/8a362615e8785dfcd65927ca1bb481c0489d3953))
- **parser:** map source offsets into docs ([`8a17a9b`](https://github.com/jolars/fatou/commit/8a17a9bbb201fcf1ac57dcc4796345e52b652193))
- **parser:** parse Julia documentation ([`3af07ba`](https://github.com/jolars/fatou/commit/3af07ba9a12b8dbbe4542b04f95d5eb32bb9be5a))
- **parser:** expose static docstrings ([`344cd96`](https://github.com/jolars/fatou/commit/344cd96474912d9eef4bbb0f7bc0ef77b9e0d083))
- **parser:** parse imported macro aliases ([`ce0eb13`](https://github.com/jolars/fatou/commit/ce0eb13bac8c1705a7afe173610b548e1842ef67))

### Bug Fixes
- **parser:** parse code blocks in list items ([`2cd1d8f`](https://github.com/jolars/fatou/commit/2cd1d8fe1ef659e655f2d0d4e132657511c0ba97))
- **parser:** match Julia on setext and admonition titles ([`35ea9d4`](https://github.com/jolars/fatou/commit/35ea9d4a064de76a47a6fdd579cf9de9ca5603d5))
- **parser:** read a link's own destination ([`f0aab27`](https://github.com/jolars/fatou/commit/f0aab27f0d730955762c7e4c8c91e9e1ca9720e1))

### Performance Improvements
- **parser:** store docstring source maps as runs ([`7a166b1`](https://github.com/jolars/fatou/commit/7a166b1e2fc24bf2516311f11241bb3ee39ae088))

## [0.5.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.4.1...fatou-parser-v0.5.0) (2026-08-25)

### Features
- **parser:** parse nested macro loop arguments ([`1a90dde`](https://github.com/jolars/fatou/commit/1a90dde91544496331d5a5be20b1e998e375a851))
- **parser:** parse dotted Unicode unary ops ([`406247e`](https://github.com/jolars/fatou/commit/406247e8d66e52df535721870d385fa099e8c999))
- **parser:** parse spaced operator calls ([`6c3fdf0`](https://github.com/jolars/fatou/commit/6c3fdf066cff69e8d6717384c7d0f95424277820))
- **parser:** recover parenthesized leading commas ([`1e08166`](https://github.com/jolars/fatou/commit/1e08166c8d00ec3f58d7afa2b8216dbc21a1a194))
- **parser:** recover leading empty list slots ([`5b5ef49`](https://github.com/jolars/fatou/commit/5b5ef49462952a17b980b3705628e04123153c1e))
- **parser:** parse var forward declarations ([`9dd14cb`](https://github.com/jolars/fatou/commit/9dd14cbb2af02e16564328c2f4aefff8a8c34558))
- **parser:** recover quoted import names ([`26ffb4d`](https://github.com/jolars/fatou/commit/26ffb4d9ce421bff93eeb989ad11370acfcf3474))
- **parser:** recover parenthesized macro signatures ([`3131255`](https://github.com/jolars/fatou/commit/3131255e088ad96407f2bbd5b6ade6cb0515f43c))
- **parser:** recover bare colon-eq and dot ([`e379a8e`](https://github.com/jolars/fatou/commit/e379a8e1ce5b65641d10915f2ec0ff13c0e7cb07))
- **parser:** parse command macro numeric args ([`d680355`](https://github.com/jolars/fatou/commit/d680355cf5114435385c1f161d0141b325157eeb))
- **parser:** parse parenthesized lambda params ([`0809d8c`](https://github.com/jolars/fatou/commit/0809d8c703b1b43c0b6c291c5e199511da4f73b6))
- **parser:** parse generator parameters ([`e59f76e`](https://github.com/jolars/fatou/commit/e59f76e425a5f2d70d646ee5d8921867676c2b21))
- **parser:** finish JuliaSyntax 1.0 migration ([`f53225d`](https://github.com/jolars/fatou/commit/f53225df9834dd0d5d8006a784c7c33b623f4ff2))

### Bug Fixes
- **parser:** lex U+1F8B2 as an arrow operator ([`ede624d`](https://github.com/jolars/fatou/commit/ede624dbc3c29aa904599158a6b0f9f562ea06aa))
- **parser:** project every field-access right operand ([`b544757`](https://github.com/jolars/fatou/commit/b544757e310712fcbd0610c9806a3925e937084e))
- **parser:** keep `do` clauses off non-call heads ([`2c3295c`](https://github.com/jolars/fatou/commit/2c3295cb433054bd01cf60145c69e6f261d7ba31))
- **parser:** report an unclosed leading-comma paren ([`9c8208d`](https://github.com/jolars/fatou/commit/9c8208d07ede2e125e32d8e8b47782bf7ec6f3d1))
- **parser:** stop operators reaching past a line comment ([`3d410b8`](https://github.com/jolars/fatou/commit/3d410b8aea1dc2398e0e4f6b85d8fc402831b9eb))
- **parser:** decode raw triple-string quotes ([`3cac3ae`](https://github.com/jolars/fatou/commit/3cac3ae8643df527c3551680c48422f5e34fe7e8))
- **parser:** escape triple-string quotes ([`ed55f05`](https://github.com/jolars/fatou/commit/ed55f05effc7a125dd7dace906514d789aa48969))
- **parser:** preserve nested matrix row order ([`003e88e`](https://github.com/jolars/fatou/commit/003e88e2f8f8b1955a938a6ce4558acfed41ca1d))
- **parser:** report invalid aliases ([`c08174d`](https://github.com/jolars/fatou/commit/c08174dd8fc5bbf9dca27fcb01c4db1f374d417d))

### Performance Improvements
- **parser:** take an operator's last char in `O(1)` ([`fd6acfd`](https://github.com/jolars/fatou/commit/fd6acfd6e37fc6611d3b405ca860381e61b712fc))

## [0.4.1](https://github.com/jolars/fatou/compare/fatou-parser-v0.4.0...fatou-parser-v0.4.1) (2026-08-16)

### Bug Fixes
- **parser:** cast the five wrapped kinds `Expr` dropped to `Other` ([`1347ed5`](https://github.com/jolars/fatou/commit/1347ed5b2e55410def89505fe1a07640eccde50f))

### Performance Improvements
- **parser:** borrow token text from the source ([`ac7f2e2`](https://github.com/jolars/fatou/commit/ac7f2e2a7ea6c68f7f24452c78d9b5df9780525c))
- **parser:** fold docstrings in one linear pass ([`4f55e60`](https://github.com/jolars/fatou/commit/4f55e6028d9ccb4893b770ccf1b2f5419892748a))

## [0.4.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.3.0...fatou-parser-v0.4.0) (2026-08-13)

### Features
- **parser:** expose `string_value` for literal decoding ([`e4c4529`](https://github.com/jolars/fatou/commit/e4c45299c6cf0cf4829efcefb8163262f19982dd))

## [0.3.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.2.0...fatou-parser-v0.3.0) (2026-08-09)

### Features
- **linter:** add `kwarg-default-mismatch` ([`d395287`](https://github.com/jolars/fatou/commit/d395287312b79f57a77a4895d207bd3ee4a8e252))

## [0.2.0](https://github.com/jolars/fatou/compare/fatou-parser-v0.1.1...fatou-parser-v0.2.0) (2026-08-07)

### Features
- **linter:** add `redundant-boolean` ([`66fd6bc`](https://github.com/jolars/fatou/commit/66fd6bc6b8022875d34f66c98d651aae82fff513))
- **parser:** accept `∈` as iteration separator ([`1f5d8d9`](https://github.com/jolars/fatou/commit/1f5d8d90bf9e7dd55d73e1b71a567870145adde7))
- **parser:** add `for outer i` iteration spec ([`69c7e2a`](https://github.com/jolars/fatou/commit/69c7e2ac09c64f526726f8148c422c33ac8218ef))
- **parser:** end keyword stmt at a generator `for` ([`215ecaf`](https://github.com/jolars/fatou/commit/215ecafeefc507f196ad6729c5ba8be393da252a))

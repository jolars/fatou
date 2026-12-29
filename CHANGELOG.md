# Changelog

## [1.0.2](https://github.com/jolars/fatou/compare/v1.0.1...v1.0.2) (2026-12-29)

### Bug Fixes

- **parser:** accept multiline module names in the refreshed oracle ([`bb38ee9`](https://github.com/jolars/fatou/commit/bb38ee9d1489ac15bdef11e1390c24a3f8453a31)), closes [#209](https://github.com/jolars/fatou/issues/209)
- **semantic:** resolve qualified string and command macros ([`d1007d3`](https://github.com/jolars/fatou/commit/d1007d3ad2419586a54303f47826c38580a45c38))
- **parser:** match JuliaSyntax on coefficients, macros and recovery ([`41adf6a`](https://github.com/jolars/fatou/commit/41adf6a463f63b97757240cd434d51c80aad0daf))

### Dependencies

- updated crates/fatou-formatter to v1.0.2
- updated crates/fatou-parser to v1.0.2

## [1.0.1](https://github.com/jolars/fatou/compare/v1.0.0...v1.0.1) (2026-12-18)

### Bug Fixes

- **deps:** patch Vite security advisory ([`af3ebe1`](https://github.com/jolars/fatou/commit/af3ebe13ccc4322353779d2bbf5f70257f9aa1aa))
- **deps:** update rust crate salsa to 0.29.0 (#190) ([`490d468`](https://github.com/jolars/fatou/commit/490d4685448ea534e576a07a57463199c1a0476c))
- **cli:** resolve lint names in their loading environment ([`b276423`](https://github.com/jolars/fatou/commit/b27642327f89d21345a99144d8932dfc182b9339)), fixes [#188](https://github.com/jolars/fatou/issues/188)
- **cli:** discover configuration per file ([`c8e4732`](https://github.com/jolars/fatou/commit/c8e47329ae7c6217df393217766487ceff602372))
- **deps:** patch docs and extension dependencies ([`b45c855`](https://github.com/jolars/fatou/commit/b45c8559487f4ffdd157baaa3e20ae8b66e630c7))

### Dependencies

- updated crates/fatou-formatter to v1.0.1
- updated crates/fatou-parser to v1.0.1

## [1.0.0](https://github.com/jolars/fatou/compare/v0.28.0...v1.0.0) (2026-12-09)

This is the first stable release of Fatou. The major user-visible changes are, however, only relevant to the Rust APIs. For users of the command-line client and the language server, there are mostly only bug fixes and performance improvements.

### Breaking changes

- make the root package binary-only ([`9b050ce`](https://github.com/jolars/fatou/commit/9b050ce3216301194fcde7ec9db0dafe195c9f98))
- release 1.0.0 ([`aff6490`](https://github.com/jolars/fatou/commit/aff6490f6ee3b4e7afcc31a94242afc448f83cf2))

### Features

- **cli:** decouple format verification from syntax edition ([`4003d5e`](https://github.com/jolars/fatou/commit/4003d5ef57d68c2d28738f7926a8208406ea890f))
- make the root package binary-only ([`9b050ce`](https://github.com/jolars/fatou/commit/9b050ce3216301194fcde7ec9db0dafe195c9f98))

### Bug Fixes

- **lsp:** reply to cancelled definition requests ([`d9b67e9`](https://github.com/jolars/fatou/commit/d9b67e9a4e3b520807433806237a751792900b02))
- **cli:** distinguish execution errors from findings ([`be2cdd5`](https://github.com/jolars/fatou/commit/be2cdd52c811863fd412efab5f073cb5f7de95f1))
- **devenv:** use Nix-provided pnpm on Linux ([`82536d5`](https://github.com/jolars/fatou/commit/82536d59a353e4040ca477ba53f9294051aca73d))
- **lsp:** honor exclusive range formatting endpoints ([`ee864fb`](https://github.com/jolars/fatou/commit/ee864fb57f101a8ac1d4dd76c50b41229408e28d))
- **deps:** patch `serde_json` vulnerabilities ([`216ad12`](https://github.com/jolars/fatou/commit/216ad1219522c6c4a0e03b7cd99e692016c533c0))

### Performance Improvements

- **lsp:** reuse line indexes for cross-file references ([`15b6cd1`](https://github.com/jolars/fatou/commit/15b6cd15ab1c22b42c85acd4b9e887551c315c7d))
- **lsp:** filter definition sites before converting ranges ([`add9c39`](https://github.com/jolars/fatou/commit/add9c394950ff44c36e0a6aa5de00a5a32adcbf9))
- **lint:** reuse method lookups during diagnostics ([`3735ad3`](https://github.com/jolars/fatou/commit/3735ad377edad684345bfbf5ad3abc232e9eab83))
- **lsp:** cache project syntax edition selection ([`9c20730`](https://github.com/jolars/fatou/commit/9c20730c77b2b1e054951e56cde1a235394feb5e))

### Dependencies

- updated crates/fatou-formatter to v1.0.0
- updated crates/fatou-parser to v1.0.0

## [0.28.0](https://github.com/jolars/fatou/compare/v0.27.0...v0.28.0) (2026-11-30)

### Features

- **lsp:** add a code action to qualify bare names ([`d0c4f53`](https://github.com/jolars/fatou/commit/d0c4f53c1fe8cf52c62013e9d76a5717ed8df15a))
- add `dead-assignment` lint rule ([`4cd3cbb`](https://github.com/jolars/fatou/commit/4cd3cbb44fc4de1095c06a8b92dbcfeae3236863))

### Bug Fixes

- **linter:** preserve library arities when workspace methods extend them ([`6ffa9b1`](https://github.com/jolars/fatou/commit/6ffa9b18ecdbb8921e9589b38fe5e98a21f0d78d)), fixes [#156](https://github.com/jolars/fatou/issues/156)
- **docs:** restore the getting started installation anchor ([`3228419`](https://github.com/jolars/fatou/commit/3228419bf0d1f1f90d42552839ea609ff1ffb951))
- retain Julia projects when their manifests fail ([`147bb32`](https://github.com/jolars/fatou/commit/147bb32c33018147db39954404d5d04679542a64))

### Performance Improvements

- **lsp:** reuse cached parses for range formatting ([`3492a81`](https://github.com/jolars/fatou/commit/3492a81bd3c856714cf448fd0c2bdcc6935ef797))
- **lsp:** reuse cached parses for rename validation ([`b72650b`](https://github.com/jolars/fatou/commit/b72650bb82633bb689e397bc924a71fe5bab689a))
- **lsp:** walk the green tree for document symbols ([`3f0e543`](https://github.com/jolars/fatou/commit/3f0e5438717a0021d164057c6426347e8bdda970))
- **lsp:** reduce document symbol traversal overhead ([`67fc827`](https://github.com/jolars/fatou/commit/67fc82750d727546d6138371f4e5fd716d396a07))

### Dependencies

- updated crates/fatou-formatter to v0.10.0
- updated crates/fatou-parser to v0.10.1

## [0.27.0](https://github.com/jolars/fatou/compare/v0.26.1...v0.27.0) (2026-11-18)

### Features

- **lsp:** refresh Julia LaTeX and emoji completions ([`4dad7bd`](https://github.com/jolars/fatou/commit/4dad7bdc2420f75960e7b1f36fdd52aa2c4cc96c))
- support Julia syntax editions ([`ab70875`](https://github.com/jolars/fatou/commit/ab708758b22519dd6ab7f3d940132cb277c27f6b))
- **lint:** check Julia 1.14 syntax compatibility ([`532ba18`](https://github.com/jolars/fatou/commit/532ba185b53e776c036a93547dd8f71a0da27401))
- **semantic:** model labeled control flow ([`95735a8`](https://github.com/jolars/fatou/commit/95735a8a888977a6468f7fd54c1555f96877151f))
- **docs:** add formatter playground ([`1127125`](https://github.com/jolars/fatou/commit/1127125fdd8144d8c38a84a8ded1b0da85b1de0c))

### Bug Fixes

- classify wrapping broadcasts as mutations ([`bdb639a`](https://github.com/jolars/fatou/commit/bdb639ac0660fd1531e07fbb9795cfc3f58f7800))

### Dependencies

- updated crates/fatou-formatter to v0.9.0
- updated crates/fatou-parser to v0.10.0

## [0.26.1](https://github.com/jolars/fatou/compare/v0.26.0...v0.26.1) (2026-11-08)

### Bug Fixes

- exit LSP after shutdown ([`31dd184`](https://github.com/jolars/fatou/commit/31dd1842564ce15ebd6ce0671b5c43c57e77556f)), fixes [#142](https://github.com/jolars/fatou/issues/142)

## [0.26.0](https://github.com/jolars/fatou/compare/v0.25.0...v0.26.0) (2026-11-07)

### Features

- configure safe formatting ([`a5e164a`](https://github.com/jolars/fatou/commit/a5e164a16e5e76e3e749b1ea9db01ea10158368a)), closes [#141](https://github.com/jolars/fatou/issues/141)

### Dependencies

- updated crates/fatou-formatter to v0.8.0

## [0.25.0](https://github.com/jolars/fatou/compare/v0.24.0...v0.25.0) (2026-10-29)

### Features

- extend script entry points with globs ([`74d2f99`](https://github.com/jolars/fatou/commit/74d2f9905de8c37a65e2428b89ac5a5576c83c3c)), closes [#134](https://github.com/jolars/fatou/issues/134)
- infer conventional script entry points ([`533816a`](https://github.com/jolars/fatou/commit/533816aabac0e25848e910a9283dde9baba49631)), closes [#134](https://github.com/jolars/fatou/issues/134)
- **linter:** align workspace rule defaults ([`fa08817`](https://github.com/jolars/fatou/commit/fa0881737136b20f118388400bad080f62ca4972))

### Bug Fixes

- **linter:** map code in nested documentation fences ([`cdb48dd`](https://github.com/jolars/fatou/commit/cdb48dd421826841eb72fd231797eae4829f1f1c))
- **linter:** recognize static `@eval` definitions ([`09850a8`](https://github.com/jolars/fatou/commit/09850a8ad48485d2a5ef5576258cc5d2d0a57112)), fixes [#133](https://github.com/jolars/fatou/issues/133)
- **index:** recover Base call signatures ([`58c9567`](https://github.com/jolars/fatou/commit/58c9567d7be4ac40a1ca84ff243d16612fcc0553)), fixes [#132](https://github.com/jolars/fatou/issues/132)
- **linter:** allow explicit callbacks for scoped effects ([`66aff6d`](https://github.com/jolars/fatou/commit/66aff6d9ae3b4af1ea3665f8a1954539902ee5c5)), fixes [#131](https://github.com/jolars/fatou/issues/131)
- **index:** harvest literal `@eval` loop methods (#128) ([`a7aee39`](https://github.com/jolars/fatou/commit/a7aee393568358f74ec917a0c515a7b93f51875d))
- **index:** treat a Vararg-annotated parameter as variadic (#126) ([`78d8f0d`](https://github.com/jolars/fatou/commit/78d8f0d491d683d9593897a88b72bcb0f89d7a96))

### Dependencies

- updated crates/fatou-formatter to v0.7.5
- updated crates/fatou-parser to v0.9.0

## [0.24.0](https://github.com/jolars/fatou/compare/v0.23.0...v0.24.0) (2026-10-20)

### Features

- **linter:** explain skipped name checks ([`84b27b9`](https://github.com/jolars/fatou/commit/84b27b90fc5412e9597b2c353419e784ed1a9683)), refs [#119](https://github.com/jolars/fatou/issues/119)

### Bug Fixes

- resolve lint workspaces through path aliases ([`6bac393`](https://github.com/jolars/fatou/commit/6bac39364497cd1144716ba2893ba61495759ce6))
- avoid macro and loop assignment false positives ([`9bce0bb`](https://github.com/jolars/fatou/commit/9bce0bb962756d0fda74ab931e84552aeb3c7936))
- track `unused-import` across included files ([`ae74bc3`](https://github.com/jolars/fatou/commit/ae74bc309b1c0d5d90fffb9ab2bb3854c5d0c515))
- preserve `@nospecialize` dispatch signatures ([`001d9eb`](https://github.com/jolars/fatou/commit/001d9eb6e951fc77def50947564b1a684b537973))

### Dependencies

- updated crates/fatou-formatter to v0.7.4
- updated crates/fatou-parser to v0.8.2

## [0.23.0](https://github.com/jolars/fatou/compare/v0.22.0...v0.23.0) (2026-10-06)

### Features

- serve docs as Markdown on request ([`aa17d8f`](https://github.com/jolars/fatou/commit/aa17d8fda7ae78770a736050390129969399c9a2))
- **config:** support extending another config ([`2adadc7`](https://github.com/jolars/fatou/commit/2adadc7f99a37e28972548a3c8773556ab3e8e89))

### Bug Fixes

- advertise homepage Markdown with Link header ([`9020fd5`](https://github.com/jolars/fatou/commit/9020fd5184b65aa42ae33af6ca02b6fa4f9361c7))
- report failed includes in script entry points ([`0ab5fa9`](https://github.com/jolars/fatou/commit/0ab5fa953869d84acdb1cba1cbcabbee299986f3)), fixes [#119](https://github.com/jolars/fatou/issues/119)
- **lsp:** watch inherited config via source path ([`3f4aad4`](https://github.com/jolars/fatou/commit/3f4aad48aed5b6e4bf8c00f86680fcb554062302))
- **config:** preserve inherited entry path spelling ([`2600ad9`](https://github.com/jolars/fatou/commit/2600ad9f5ffe847271fa0cd2feeb8bb48508d78a))
- update yanked yoke-derive lock entry ([`601e293`](https://github.com/jolars/fatou/commit/601e293c45863e3133b6e41e2e4411b13ea87999))
- bind property destructuring names ([`d0f4164`](https://github.com/jolars/fatou/commit/d0f416484651ae76bfe005a469ff7ec00877f13d)), fixes [#116](https://github.com/jolars/fatou/issues/116)

## [0.22.0](https://github.com/jolars/fatou/compare/v0.21.0...v0.22.0) (2026-09-29)

### Features
- enable undefined names for script programs ([`e3f49c5`](https://github.com/jolars/fatou/commit/e3f49c5fe76499613503a044be4abaf45610a40c))
- support explicit script entry points ([`e6115e6`](https://github.com/jolars/fatou/commit/e6115e6bf80d774edfd06d703101895910d3057b)), closes [#109](https://github.com/jolars/fatou/issues/109)

### Bug Fixes
- **deps:** bump salsa to 0.28.5 ([`d6543dc`](https://github.com/jolars/fatou/commit/d6543dc4eaba2611932b6c05283558ab67081595))

### Dependencies
- updated crates/fatou-formatter to v0.7.3
- updated crates/fatou-parser to v0.8.1

## [0.21.0](https://github.com/jolars/fatou/compare/v0.20.0...v0.21.0) (2026-09-21)

### Features
- add `extend-select` for lint rules ([`4e4cd75`](https://github.com/jolars/fatou/commit/4e4cd75d65bce40c89cfbbd583d1b64626ccaf88)), refs [#109](https://github.com/jolars/fatou/issues/109)

### Bug Fixes
- **deps:** raise Salsa minimum to 0.28.4 ([`811e682`](https://github.com/jolars/fatou/commit/811e682bb0d5264d2203e0a2c5bc3b9d3f3d1637))
- **semantic:** model `Test.@testset` local scopes ([`b7e0533`](https://github.com/jolars/fatou/commit/b7e0533e396505706aa227c1b4c4fdb565146b96)), fixes [#108](https://github.com/jolars/fatou/issues/108)
- **lsp:** synchronize package entry renames ([`6eda616`](https://github.com/jolars/fatou/commit/6eda6167a9838a85a2259a541a7ca4a432814497))

### Performance Improvements
- **build:** enable ThinLTO with one codegen unit ([`feed947`](https://github.com/jolars/fatou/commit/feed947203d9312543dec815ca5f6a3a2e865e31))

### Dependencies
- updated crates/fatou-formatter to v0.7.2

## [0.20.0](https://github.com/jolars/fatou/compare/v0.19.0...v0.20.0) (2026-09-15)

### Features
- refresh Julia 1.13 built-ins and completions ([`edcc5b5`](https://github.com/jolars/fatou/commit/edcc5b568d7460977bf9643045ce1604659e64b7))

### Performance Improvements
- **lsp:** cache Markdown navigation by docstring ([`3678ca5`](https://github.com/jolars/fatou/commit/3678ca5c13f9bb2706b16e12de3f5b889d696724))

### Dependencies
- updated crates/fatou-formatter to v0.7.1
- updated crates/fatou-parser to v0.8.0

## [0.19.0](https://github.com/jolars/fatou/compare/v0.18.0...v0.19.0) (2026-09-10)

### Features
- **lsp:** show registry versions and dependency upgrades ([`26bc83a`](https://github.com/jolars/fatou/commit/26bc83a6836268e91062efe167ba8b8a1b556ab9))
- **lsp:** update dependency bounds in `Project.toml` ([`bad32ae`](https://github.com/jolars/fatou/commit/bad32aedd3aec09a3e015f54db021b6f4689358a))
- **config:** publish JSON schema ([`2c2ed0f`](https://github.com/jolars/fatou/commit/2c2ed0f9e479f3e617a73ac635dcf83c225461dc))
- **cli:** add safe formatting mode ([`150ea3d`](https://github.com/jolars/fatou/commit/150ea3df9a3b5847138256b76cef7245445cf984)), closes [#93](https://github.com/jolars/fatou/issues/93)

### Dependencies
- updated crates/fatou-formatter to v0.7.0
- updated crates/fatou-parser to v0.7.0

## [0.18.0](https://github.com/jolars/fatou/compare/v0.17.0...v0.18.0) (2026-08-27)

### Features
- **lint:** check Julia documentation ([`1baa96a`](https://github.com/jolars/fatou/commit/1baa96a6319d25fb26aa5f0f2789ec02ff4bf8a3))
- **lsp:** add docstring language features ([`97f9086`](https://github.com/jolars/fatou/commit/97f90860fa7bcc2879b610b3996b93a1411e256e))
- index documentation semantically ([`5d4ec9c`](https://github.com/jolars/fatou/commit/5d4ec9c5bc451b5a790d92e2292d554b8ca3fffe))
- **lint:** add Test rule bundle ([`fc0759f`](https://github.com/jolars/fatou/commit/fc0759fdb27b1823874c8f9a4fb981984fd8f204))
- **parser:** parse imported macro aliases ([`ce0eb13`](https://github.com/jolars/fatou/commit/ce0eb13bac8c1705a7afe173610b548e1842ef67))

### Bug Fixes
- **lsp:** correct documentation completion, definition, and painting ([`63b429a`](https://github.com/jolars/fatou/commit/63b429ace9953c6bcecbb8adb00458c54a73d9fe))
- **lint:** make the docstring reference rule opt-in ([`3f1bbe8`](https://github.com/jolars/fatou/commit/3f1bbe8a9a5c5b0f129345a89f2c106e3205db73))
- **formatter:** preserve unary numeric calls ([`09320a9`](https://github.com/jolars/fatou/commit/09320a9e1b847ce2863031955f0ccb3f5efd36fc))
- **formatter:** preserve operator call commas ([`cbe6d31`](https://github.com/jolars/fatou/commit/cbe6d31edd16a9411e8741493aaa00e70b0968a7))
- **formatter:** preserve trailing semicolons ([`3e9a47f`](https://github.com/jolars/fatou/commit/3e9a47f5495848d69b597dcd52e448b00e202f78))
- **formatter:** preserve macro argument gaps ([`26297a8`](https://github.com/jolars/fatou/commit/26297a8b4d67fe51270467467dbae54af544129a))
- **formatter:** preserve where brace shapes ([`52d7fbc`](https://github.com/jolars/fatou/commit/52d7fbc3d256fec4e42d3b1da368c87f3460f1a9))
- **formatter:** preserve grouped hex width ([`05b2f72`](https://github.com/jolars/fatou/commit/05b2f7237dd4f0982028928e9798d9b65db11219)), closes [#92](https://github.com/jolars/fatou/issues/92)

### Dependencies
- updated crates/fatou-formatter to v0.6.0
- updated crates/fatou-parser to v0.6.0

## [0.17.0](https://github.com/jolars/fatou/compare/v0.16.0...v0.17.0) (2026-08-26)

### Features
- **formatter:** align trailing comments ([`132272b`](https://github.com/jolars/fatou/commit/132272b3ccfe076a8eb8eff261e021e524d9c9b6))

### Dependencies
- updated crates/fatou-formatter to v0.5.0

## [0.16.0](https://github.com/jolars/fatou/compare/v0.15.0...v0.16.0) (2026-08-25)

### Features
- **formatter:** hug bracketed splats ([`d5da2eb`](https://github.com/jolars/fatou/commit/d5da2eb121b09747fb87e336bd9cb63938d19989))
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

### Bug Fixes
- **parser:** decode raw triple-string quotes ([`3cac3ae`](https://github.com/jolars/fatou/commit/3cac3ae8643df527c3551680c48422f5e34fe7e8))
- **parser:** escape triple-string quotes ([`ed55f05`](https://github.com/jolars/fatou/commit/ed55f05effc7a125dd7dace906514d789aa48969))
- **parser:** preserve nested matrix row order ([`003e88e`](https://github.com/jolars/fatou/commit/003e88e2f8f8b1955a938a6ce4558acfed41ca1d))
- **parser:** report invalid aliases ([`c08174d`](https://github.com/jolars/fatou/commit/c08174dd8fc5bbf9dca27fcb01c4db1f374d417d))

### Performance Improvements
- bound formatting diffs ([`ff74f68`](https://github.com/jolars/fatou/commit/ff74f681ff193abfd98eabef54557c49544b1428))

### Dependencies
- updated crates/fatou-formatter to v0.4.0
- updated crates/fatou-parser to v0.5.0

## [0.15.0](https://github.com/jolars/fatou/compare/v0.14.0...v0.15.0) (2026-08-16)

### Features
- **lsp:** send line-scoped formatting edits ([`6855e63`](https://github.com/jolars/fatou/commit/6855e63193a65c9c9ab1fb40ca7e2eae8c09c672))

### Bug Fixes
- **text:** restore `replace_range`'s panic contract ([`25dc59d`](https://github.com/jolars/fatou/commit/25dc59d97489350182506fb5baae83aae3db7027))

### Performance Improvements
- **text,lsp:** back document text with `Arc<str>` ([`6668392`](https://github.com/jolars/fatou/commit/6668392f133db4fb699dfd9219e7eb3e1ab46c93))
- **check:** line-diff with Patience, not the default Myers ([`624f816`](https://github.com/jolars/fatou/commit/624f8168a251199b914bfcec5f55e26a24955578))
- **lint:** render findings without rescanning the file each time ([`e3c8afc`](https://github.com/jolars/fatou/commit/e3c8afc5744326cd6499b7cbf446d00c64218e0e))

### Dependencies
- updated crates/fatou-formatter to v0.3.3
- updated crates/fatou-parser to v0.4.1

## [0.14.0](https://github.com/jolars/fatou/compare/v0.13.0...v0.14.0) (2026-08-13)

### Features
- **lsp:** ask the client to re-request inlay hints ([`e909f9f`](https://github.com/jolars/fatou/commit/e909f9ffa1927f2013e5296ef27e4bce09536c91))
- **lsp:** link a manifest's dev'd path entries ([`be3ec4a`](https://github.com/jolars/fatou/commit/be3ec4a96c4ac4a88d9787c5c27cb83460c46ba9))
- **lsp:** show a dependency's resolved version inline ([`085e9c6`](https://github.com/jolars/fatou/commit/085e9c60acca9330afc88f8636d45e157520593a))
- **lsp:** link dependency names to their package ([`8edc445`](https://github.com/jolars/fatou/commit/8edc445734dd87128657e74085f591a3d748ad7a))
- **lsp:** hover a dependency for its version and path ([`4d77049`](https://github.com/jolars/fatou/commit/4d770497ea1b6b153e3bf6f02355e435352a0ac3))
- **lsp:** go to a dependency's source from a project file ([`f6fe8a1`](https://github.com/jolars/fatou/commit/f6fe8a1d7a668f32407e390ad3014783a3bdf06d))
- **index:** locate a project file's dependency entries ([`cdd07e3`](https://github.com/jolars/fatou/commit/cdd07e3ce5ae57f34c9a554bf80acdcdf6807c7d))
- **lsp:** give an open project file its own route ([`f51a483`](https://github.com/jolars/fatou/commit/f51a483a69f4e26de7881b3fe3c62bac0f67b760))
- **lsp:** feed an open project file to the database ([`95acc26`](https://github.com/jolars/fatou/commit/95acc264097f7f4a081feec166e4de954d7a9152))
- **incremental:** derive declared deps from the project file ([`9688be0`](https://github.com/jolars/fatou/commit/9688be0330ae1a2fb43714a8862704db18dceb17))
- **index:** record each workspace project file's path ([`1b31ae3`](https://github.com/jolars/fatou/commit/1b31ae303c413461366232e0a30c122702035921))
- **env:** name a project's declared dependencies once ([`abd60d1`](https://github.com/jolars/fatou/commit/abd60d1b404a382e3e6c9bb733e0bb1527149531))
- **index:** add the six project-file semantic checks ([`687fe63`](https://github.com/jolars/fatou/commit/687fe63c11a7cc2924a5da7ac9f02da23a67f387))
- **lsp:** publish project-file diagnostics from the harvester ([`dff678f`](https://github.com/jolars/fatou/commit/dff678f665cfe740787385a1d50380d9aba737a5))
- **index:** add project-file syntax checks ([`244efd3`](https://github.com/jolars/fatou/commit/244efd39e583159b214abd058e3e78ceff4e7ea0))
- **linter:** add the `unnecessary-nesting` rule ([`17a8008`](https://github.com/jolars/fatou/commit/17a80086f259a5c8724f0d475de9311203c7abc7))
- **linter:** flag a fixed regex in every pattern position ([`d0b5c93`](https://github.com/jolars/fatou/commit/d0b5c93634df42539c52d841ec8e9f90f3a265c3))
- **linter:** read `contains` in the regex-literal rules ([`4da0bb6`](https://github.com/jolars/fatou/commit/4da0bb612c1b090c833395ad6364b698b494551c))
- **linter:** add the occursin regex-literal rules ([`c33ee54`](https://github.com/jolars/fatou/commit/c33ee547e2ae957b7eaa700067fc293ef10d7422))
- **linter:** add the eager-broadcast rule family ([`9a49535`](https://github.com/jolars/fatou/commit/9a4953573d63841bde6a9dfc8aa5188b458a29d6))
- **linter:** add `invalid-type-declaration` ([`79c51b8`](https://github.com/jolars/fatou/commit/79c51b8e3d76dbd571f1b20764c8c1b4f782431a))
- **linter:** add the suppression meta-rule family ([`fb8aa07`](https://github.com/jolars/fatou/commit/fb8aa07ec7fef4c7974d891ac3c4973ba005369b))
- **cli:** read stdin from `-`, not a bare terminal ([`ffb0982`](https://github.com/jolars/fatou/commit/ffb09825c36e3ad91ebd68b2bfa35a31b7bbb862))
- **linter:** add `non-public-access` ([`2b5bef6`](https://github.com/jolars/fatou/commit/2b5bef68176e5d97076cb914c5a854dd81c7c123))

### Bug Fixes
- **lsp:** never route a `.toml` through the Julia parser ([`dfcff18`](https://github.com/jolars/fatou/commit/dfcff18d1390f146c6f896b2238315139b9d2ec0))
- **lsp:** sync a watched project file to disk ([`b2ffbd4`](https://github.com/jolars/fatou/commit/b2ffbd47cc2f6a4c3915ef22d49d013aa6422b54))
- **lsp:** normalize a definition target's path ([`ac5ebfa`](https://github.com/jolars/fatou/commit/ac5ebfa813eeebf852392105ad065f76954489b2))
- **lsp:** refresh open documents for push clients too ([`ee66f81`](https://github.com/jolars/fatou/commit/ee66f815d12091d325b2273af72760d9e3be33a8))
- **lsp:** never parse an environment file as Julia ([`094e96d`](https://github.com/jolars/fatou/commit/094e96dd7648b8e5b9d71939ea08f8ceecfe2387))
- **lsp:** repair the windows-gated rename test ([`852b169`](https://github.com/jolars/fatou/commit/852b169271cb6402efcb989b87488b43c0de8892))
- **project:** decode string escapes in include paths ([`2c0854d`](https://github.com/jolars/fatou/commit/2c0854d851ee57dc1acb1f2e004c8a4d329a7e73))

### Performance Improvements
- **lsp:** ignore a project file no package claims ([`89b6e97`](https://github.com/jolars/fatou/commit/89b6e970d42f5ba39345ae8d554e3ad0d0c5ac44))
- **lsp:** share one line table across a document's readers ([`a054ecf`](https://github.com/jolars/fatou/commit/a054ecf6807390764132d98ed829bc892bf683bb)), closes [#76](https://github.com/jolars/fatou/issues/76)
- **lsp:** patch the line table across edits ([`6f949d5`](https://github.com/jolars/fatou/commit/6f949d5d3c9311a6f44b636fb83b0fa71d3f401b)), refs [#76](https://github.com/jolars/fatou/issues/76)

### Dependencies
- updated crates/fatou-formatter to v0.3.2
- updated crates/fatou-parser to v0.4.0

## [0.13.0](https://github.com/jolars/fatou/compare/v0.12.0...v0.13.0) (2026-08-09)

### Features
- **bench:** add a language-server memory benchmark ([`599e8e5`](https://github.com/jolars/fatou/commit/599e8e5e338918785ba5895f6df5dac3c2b99ec4))
- **linter:** add `shadowed-base-name` ([`edd3170`](https://github.com/jolars/fatou/commit/edd31706eec851264f15646042f93e325b2800c5))
- **linter:** add `function-has-no-methods` ([`f756c7c`](https://github.com/jolars/fatou/commit/f756c7c3dd6d64373bbc87c58e3b8bfdc09f5ef9))
- **linter:** add `kwarg-default-mismatch` ([`d395287`](https://github.com/jolars/fatou/commit/d395287312b79f57a77a4895d207bd3ee4a8e252))
- **lsp:** rename files and folders ([`427427e`](https://github.com/jolars/fatou/commit/427427e0d346ec99526730998e8b33f9d5b06db2))
- **linter:** add `unresolved-import` ([`7c6bd5b`](https://github.com/jolars/fatou/commit/7c6bd5b717040e775d51f58d3fe91160f09d6232))

### Bug Fixes
- **linter:** keep type args in duplicate-method identity ([`02c3f6d`](https://github.com/jolars/fatou/commit/02c3f6de70fabd0b45f18438ede9d1161b468964)), closes [#75](https://github.com/jolars/fatou/issues/75)

### Dependencies
- updated crates/fatou-parser to v0.3.0

## [0.12.0](https://github.com/jolars/fatou/compare/v0.11.1...v0.12.0) (2026-08-07)

### Features
- **linter:** add `redundant-boolean` ([`66fd6bc`](https://github.com/jolars/fatou/commit/66fd6bc6b8022875d34f66c98d651aae82fff513))
- **linter:** add `comparison-negation` ([`a7d62bc`](https://github.com/jolars/fatou/commit/a7d62bc8bd9e4c1f1f55a24385c5450577b1f9ed))
- **linter:** add `length-zero` ([`ec32b98`](https://github.com/jolars/fatou/commit/ec32b98d765fb2766477c854f0d562c99b23dbbf))
- **linter:** add `typeof-comparison` ([`9226fda`](https://github.com/jolars/fatou/commit/9226fda6a7db289dc2b481a0c22811434a30ac73))
- **parser:** accept `∈` as iteration separator ([`1f5d8d9`](https://github.com/jolars/fatou/commit/1f5d8d90bf9e7dd55d73e1b71a567870145adde7))
- **parser:** add `for outer i` iteration spec ([`69c7e2a`](https://github.com/jolars/fatou/commit/69c7e2ac09c64f526726f8148c422c33ac8218ef))
- **linter:** add `loop-variable-shadow` ([`ba42f66`](https://github.com/jolars/fatou/commit/ba42f66cbf4294a582550e556c2f9d04b8f89fed))
- **linter:** add `duplicate-method` ([`692ae0e`](https://github.com/jolars/fatou/commit/692ae0e5bbc6b7c9553351ddcba508e4f2f1d004))
- **linter:** link findings to the rule reference ([`8b5bf31`](https://github.com/jolars/fatou/commit/8b5bf3113194cb431cda3433b052a310c664a61c))
- **linter:** mark fix applicability in help line ([`deb1b9b`](https://github.com/jolars/fatou/commit/deb1b9b1049f793240dd86dfb88749e3b69003da))
- **linter:** add `unreachable-code` ([`7495714`](https://github.com/jolars/fatou/commit/74957141cf0006d7f1e6d39af3d8e06353edfa6a))
- **parser:** end keyword stmt at a generator `for` ([`215ecaf`](https://github.com/jolars/fatou/commit/215ecafeefc507f196ad6729c5ba8be393da252a))
- **linter:** add `local-const` ([`644a5dd`](https://github.com/jolars/fatou/commit/644a5ddb151d4ee1602b4e96745ebf9856dd845c))
- **linter:** add `global-const-in-function` ([`c6c2b0a`](https://github.com/jolars/fatou/commit/c6c2b0a35c96cc80a0459b191431349532ddf694))
- **linter:** add `const-local` ([`2b14b32`](https://github.com/jolars/fatou/commit/2b14b3271d40d76a6ab5bb47121abd28eaa1df0b))
- **linter:** add `duplicate-keyword-argument` ([`4de42e5`](https://github.com/jolars/fatou/commit/4de42e5c042fa07306466eb051c206b775081b28))

### Bug Fixes
- **incremental:** shield edited buffers from a sweep ([`94ac7a5`](https://github.com/jolars/fatou/commit/94ac7a5f2dc71d5e1cd6252bbf263c411de3cd43))

### Dependencies
- updated crates/fatou-formatter to v0.3.0
- updated crates/fatou-parser to v0.2.0

## [0.11.1](https://github.com/jolars/fatou/compare/v0.11.0...v0.11.1) (2026-08-07)

### Bug Fixes
- **deps:** require `fatou-parser` 0.1.1 ([`2f6a764`](https://github.com/jolars/fatou/commit/2f6a764f2d21185f8d73677a82b65500e973a6d3))

### Dependencies
- updated crates/fatou-formatter to v0.2.1

## [0.11.0](https://github.com/jolars/fatou/compare/v0.10.0...v0.11.0) (2026-08-07)

### Breaking changes
- **config:** stop discovery at the repository root ([`19b5289`](https://github.com/jolars/fatou/commit/19b5289c878d5179130d8fdb93d4846c6b840ffa))

### Features
- **lsp:** complete LaTeX and emoji sequences ([`501624d`](https://github.com/jolars/fatou/commit/501624d153495e2de5f8a7e5c8bdbc14a5627c4b)), closes [#70](https://github.com/jolars/fatou/issues/70)
- **code:** add feature toggles for the extension ([`c63f731`](https://github.com/jolars/fatou/commit/c63f7312edf0105d38f376d0160d64d4967ad503))
- **bench:** add DataFrames corpus and two single-file targets ([`74eb785`](https://github.com/jolars/fatou/commit/74eb7858743ad8706b69b9ec97e6905467b7ac6c))
- **lint:** add `duplicate-include` rule ([`f95e44c`](https://github.com/jolars/fatou/commit/f95e44c9645e195c292717adc226ff28880ed4b4))
- **lint:** add unsafe fix for `index-from-length` ([`2c126ea`](https://github.com/jolars/fatou/commit/2c126ea98ef7261bade3693d4b9584693772132c))
- **formatter:** add `serde` and `schema` features ([`010f07c`](https://github.com/jolars/fatou/commit/010f07cde08ab22b02932512fecb74188e994182))
- **cli:** add global `--quiet` to trim `format --check` ([`06ffd50`](https://github.com/jolars/fatou/commit/06ffd503ce26c92ed74b551ab037281636fe6507))
- **linter:** add per-rule config and `discouraged-function` ([`c46a9c8`](https://github.com/jolars/fatou/commit/c46a9c8eecd5ebbdca1f14ca8c02569b07519b47))
- **semantic:** add per-region control-flow graph ([`75c14ac`](https://github.com/jolars/fatou/commit/75c14aca5022fb0e5b2320fd0f0fb8ee1c1d5835))
- **linter:** add shared call-shape matcher module ([`cb66218`](https://github.com/jolars/fatou/commit/cb66218d7e7aeb6aa1bd613f7885d560dd7f616e))
- **linter:** add base-resolution helpers to RuleContext ([`c4b92fd`](https://github.com/jolars/fatou/commit/c4b92fd9f1b73179e7df6ea22d9cb2016f640d21))
- **linter:** add missing-comparison rule ([`e69da85`](https://github.com/jolars/fatou/commit/e69da85490c008ab605777c1796d7728c14cce1d))
- **config:** stop discovery at the repository root ([`19b5289`](https://github.com/jolars/fatou/commit/19b5289c878d5179130d8fdb93d4846c6b840ffa))
- **config:** support a global user config ([`223c96f`](https://github.com/jolars/fatou/commit/223c96fa19a8d0b64c5906609c4e83ef7f2c12f8)), closes [#69](https://github.com/jolars/fatou/issues/69)
- **formatter:** hug only a sole trailing item ([`bc23056`](https://github.com/jolars/fatou/commit/bc23056ea6c004e7a6d0e26d1f545f0f8730078d))
- **parser:** let string-content reparse span newlines ([`30e983d`](https://github.com/jolars/fatou/commit/30e983d0e17b5163c4fbd5bac2141a904b600656))
- **parser:** reparse string content at the token tier ([`70e6c9f`](https://github.com/jolars/fatou/commit/70e6c9feda5e9a68a740b9cb95461ab41c9eef46))
- **parser:** add precise LSP edit reparse tier ([`f105b39`](https://github.com/jolars/fatou/commit/f105b3914570bd141e07dfbd2d16c21362877fbd))
- **parser:** add top-level statement reparse tier ([`52dd6d9`](https://github.com/jolars/fatou/commit/52dd6d97998e66ebe8541641fe530aec6f128d76))
- **parser:** add token-tier reparse splice ([`58365d6`](https://github.com/jolars/fatou/commit/58365d6d43f43e202f99689523541992841d7179))
- **parser:** reparse infra and salsa side-channel ([`6ea9a6d`](https://github.com/jolars/fatou/commit/6ea9a6dab640dbb647a345a9bf005ef34438d350))
- **linter:** add index-from-length rule ([`812413c`](https://github.com/jolars/fatou/commit/812413c0de5a1629f719fd32f1a259251ba9fcfe))
- **formatter:** where-priority for return-type sigs ([`f4b423c`](https://github.com/jolars/fatou/commit/f4b423c970dff916b14ad16c5aa8f96376bb8f74))

### Bug Fixes
- **lint:** count a generator as one positional argument ([`2d9ec6b`](https://github.com/jolars/fatou/commit/2d9ec6b3eaf40a46d1fa417e6ec43b4e171539a0))
- **bench:** report files JuliaFormatter cannot rewrite ([`70f70b9`](https://github.com/jolars/fatou/commit/70f70b9b00580409298df8d02fa178dd974fa026))
- **docs:** exclude `doc-utils` from the cargo workspace ([`150917f`](https://github.com/jolars/fatou/commit/150917f35b07199c50a364c46648ea9b9e703ffc))
- **config:** honor `$HOME` and `%APPDATA%` on Windows ([`b376c0c`](https://github.com/jolars/fatou/commit/b376c0c3aa8ec65fe08a94fbb09a7ddc5d391a11))
- **parser:** close three gaps in the reparse guards ([`50eb35a`](https://github.com/jolars/fatou/commit/50eb35a0e775471ca23da2223a444bf404187489))
- **lsp:** match only the minted synthetic path shape ([`6d615ed`](https://github.com/jolars/fatou/commit/6d615ede10760339867037b38626a3327f5bb82e))
- **parser:** bound reparse cost and cache growth ([`fa1cae0`](https://github.com/jolars/fatou/commit/fa1cae0aee5219d1fe4a02b2c9c69d97d3e86e52))
- **parser:** guard neighbor coupling across a trivia region ([`3bbc075`](https://github.com/jolars/fatou/commit/3bbc07548e80cf4709491680185f7068d7432767))
- **lsp:** give each non-file URI its own tracked path ([`81e0fcc`](https://github.com/jolars/fatou/commit/81e0fcc30fcfb014cc1154b8a6db8d3b99868b5b))
- **lsp:** drop queued analyses on document close ([`0f207d5`](https://github.com/jolars/fatou/commit/0f207d51211945047873ae1480a15b99149dc7de))
- **lexer:** keep multi-byte chars whole in string escapes ([`065a69a`](https://github.com/jolars/fatou/commit/065a69a87d067c95b3c6f9eed2a944a4ec92de99))
- **installer:** detect musl/glibc in oneline installer ([`6d460fd`](https://github.com/jolars/fatou/commit/6d460fd8f33163f9fb784cab9e6b23b925b1c80f))
- **npm:** fall back to musl when glibc build fails ([`4897836`](https://github.com/jolars/fatou/commit/48978367e8dcda0895c42e60c6d39c18a744c115))

### Performance Improvements
- **semantic:** index unreachable statements by range ([`0662c8d`](https://github.com/jolars/fatou/commit/0662c8d3a0e5e504c45109ae21c9cade643cb85d))

### Dependencies
- updated crates/fatou-formatter to v0.2.0

## [0.10.0](https://github.com/jolars/fatou/compare/v0.9.0...v0.10.0) (2026-08-03)

### Features
- **formatter:** break args before a short where bound ([`a9b62c1`](https://github.com/jolars/fatou/commit/a9b62c18c87106f1ea6fdf0ac4f0dda9bb3cd093))
- **formatter:** glue sole brace/bracket macro arg ([`dcf2d87`](https://github.com/jolars/fatou/commit/dcf2d874c9134217ec063828616c44109d2cc06e))
- **linter:** add `type-piracy` rule ([`7c5d935`](https://github.com/jolars/fatou/commit/7c5d935182b2ca39aac0c184798a93a12f170c95))
- **parser:** add debug-only event balance check ([`cca89c2`](https://github.com/jolars/fatou/commit/cca89c2b02e7b3a0a9deeceb11de65304ff40a83))
- **build:** add installation scripts ([`16b941a`](https://github.com/jolars/fatou/commit/16b941ae00b38443c55c406e571d017459930485))
- **build:** add deb and rpm packages ([`fd823b5`](https://github.com/jolars/fatou/commit/fd823b5f33933bd6b387a31d68998d0319b477ef))
- **resolve:** resolve sibling `using`/`import` cross-file ([`fd6d0cb`](https://github.com/jolars/fatou/commit/fd6d0cbda681161ff9defcf811f4afef59703440))

### Bug Fixes
- **formatter:** drop magic comma after space-form macrocall ([`6068f60`](https://github.com/jolars/fatou/commit/6068f600c12762b0d0fb96904a0210edc55d3e94)), closes [#56](https://github.com/jolars/fatou/issues/56)
- **incremental:** pin workspace seed order by path ([`3a6ad4d`](https://github.com/jolars/fatou/commit/3a6ad4dedc82d82a23515c3ad62423520f4c4687))
- **resolve:** count quoted and operator import uses ([`239d05b`](https://github.com/jolars/fatou/commit/239d05b49c533139aff3b7bf6414affe55f50c8f))
- **parser:** fold macro trailing comma into tuple arg ([`e3b0254`](https://github.com/jolars/fatou/commit/e3b0254424cb7e91a09603f9a80575337703449f))
- **resolve:** resolve a module's own name in workspace tier ([`f2b7fa5`](https://github.com/jolars/fatou/commit/f2b7fa5fec9534b7f76571161fda68cf62fa3f66))
- **index:** export each module's own name from harvest ([`0d75046`](https://github.com/jolars/fatou/commit/0d750466dd391bcd15283151e10f7a0882db0541))
- **semantic:** count interpolation in prefixed string macros ([`366b5c1`](https://github.com/jolars/fatou/commit/366b5c166b19ea9a16d6f8fca902e67f0134aa08))
- **semantic:** treat infix operator defs as method extensions ([`078294e`](https://github.com/jolars/fatou/commit/078294e0d56e0ef341b77f2d3fa256277a8ef8cf)), closes [#53](https://github.com/jolars/fatou/issues/53)
- **lint:** exempt attribute-DSL macro blocks from unused-binding ([`30370d7`](https://github.com/jolars/fatou/commit/30370d7452221ff117120a31e3a7ad85e636fb7c))
- **semantic:** bind typed defaulted params instead of flagging them ([`b37811a`](https://github.com/jolars/fatou/commit/b37811adf47971ea65043c0b43cd4c8f418a76a8))
- **semantic:** count string and command macro use as import use ([`70be463`](https://github.com/jolars/fatou/commit/70be4634ae457df943069451d49f9dd5416b4197))
- **lint:** exempt macro-call blocks from redefined-constant ([`df4abae`](https://github.com/jolars/fatou/commit/df4abaeacfc4618083fda3b78a43df99944947b0))

## [0.9.0](https://github.com/jolars/fatou/compare/v0.8.0...v0.9.0) (2026-08-01)

### Features
- **formatter:** stop pair-tail hug in multi-item lists ([`cdd8485`](https://github.com/jolars/fatou/commit/cdd8485867176bbb0df157c10cd8a3cbd8315ba0))
- **lint:** add julia-version-compat rule ([`e9b55dd`](https://github.com/jolars/fatou/commit/e9b55dd8cafde4db39f0482358d9c7e212255c3d))
- resolve and thread a Julia target version into the linter ([`cbee3e3`](https://github.com/jolars/fatou/commit/cbee3e3247cbc3bb2b78502a24790a5b15a32c8a))
- **environment:** read [compat].julia and Manifest julia_version ([`285f211`](https://github.com/jolars/fatou/commit/285f2114445e8ac79fe737b1b8fc3d0d880f2958))
- add Julia version types and compat parser ([`5d1ef0c`](https://github.com/jolars/fatou/commit/5d1ef0c721774690477a3687108ab9f7d18d388f))
- **lsp:** on-disk package index cache + parallel harvest ([`26f6688`](https://github.com/jolars/fatou/commit/26f668807b45c4e39f4a98fa78c4e1f0a7430b04))
- **lsp:** content-derived pull resultId ([`9b8ec30`](https://github.com/jolars/fatou/commit/9b8ec30ff6f5cd48c9cdf897ad0a77ae1e5001b9))
- **lsp:** work-done progress for the harvester ([`ecaee83`](https://github.com/jolars/fatou/commit/ecaee83defcf0826c96eddabb24a30854a78c72e))
- **lsp:** request cancellation and stale-read protocol ([`599adbb`](https://github.com/jolars/fatou/commit/599adbb0c24059e204640d7b8cf4f0c4b7f9bb65))
- **formatter:** break args before a single-param where ([`8d7f4f0`](https://github.com/jolars/fatou/commit/8d7f4f01e3c3d36f3830b8b91be1ad6c941a1502))

### Bug Fixes
- **lint:** exempt @static and quoted code from constant-condition ([`26e061c`](https://github.com/jolars/fatou/commit/26e061c0713f76e8e65394e234d65bde0ec946a3))
- **lint:** let macro args suppress break-outside-loop ([`0d2c8c5`](https://github.com/jolars/fatou/commit/0d2c8c54d6714a9b0737d9dba755bd83281dd3ea))
- **lint:** stop redefined-constant on declarations and callable consts ([`987ed72`](https://github.com/jolars/fatou/commit/987ed72e94d1a6dde21eb30ae8efb61a62baef8b))
- **semantic:** count method extension as import use ([`19edf76`](https://github.com/jolars/fatou/commit/19edf7672d776e4b58407a7f93bb4de08abeb11f))
- **semantic:** bind params in operator-named signatures ([`a80e9bd`](https://github.com/jolars/fatou/commit/a80e9bd0da9f62260f87dd4325d5cfc625351f2a))
- **semantic:** ignore macro keyword arguments as bindings ([`79a9af0`](https://github.com/jolars/fatou/commit/79a9af0eb326668180f3f2401c8577b42662d44d))
- **semantic:** treat const and @kwdef struct fields as fields ([`79e7981`](https://github.com/jolars/fatou/commit/79e7981b7d6aa1fc82fcdf5f81d7e51bca1efd51))
- **format:** preserve trailing top-level `;` ([`eef8d62`](https://github.com/jolars/fatou/commit/eef8d628b416cf586c6ccebe3cdb2e98ff63c6bb))

## [0.8.0](https://github.com/jolars/fatou/compare/v0.7.0...v0.8.0) (2026-07-30)

### Features
- **formatter:** don't hug a trailing bare bracket literal ([`ffcdc0e`](https://github.com/jolars/fatou/commit/ffcdc0e7bec0479a6340e5ba1ac96a1a52281f4f))
- **formatter:** break selector imports colon-first ([`a25b268`](https://github.com/jolars/fatou/commit/a25b268fa4989c1efc28adb7a026fec97c9d9d6c))
- **parser:** split macro space-arg at spaced opener ([`9ba0054`](https://github.com/jolars/fatou/commit/9ba0054fe1cf80028b0a1d8b20578e3f3065e85b))
- **parser:** juxtapose error numerics with unknown chars ([`78c9a6f`](https://github.com/jolars/fatou/commit/78c9a6fbcf0857ed7e9a337c6ce793507aff9e66))
- **lexer:** flag malformed hex float literals ([`9d609f5`](https://github.com/jolars/fatou/commit/9d609f509c442413a24d4984156904393a537775))
- **parser:** NFC-normalize identifiers in s-expr projector ([`d75637d`](https://github.com/jolars/fatou/commit/d75637d612afcea539d6c105e4801614db318559))
- **parser:** add stuck-loop step guard to ParserCtx ([`3114c84`](https://github.com/jolars/fatou/commit/3114c848d936137e298fe8e7e077033c5df9a532))
- **lsp:** guard writer and main loop against panics ([`882e621`](https://github.com/jolars/fatou/commit/882e6215210ae89fb78edf21375a4f6935c591e4))
- **parser:** parse Julia 1.14's `typegroup … end` ([`ace9295`](https://github.com/jolars/fatou/commit/ace9295e0d6f7071c78820a2758e91c768e6fac5))
- **parser:** accept an interpolation as an import-path component ([`ed0a302`](https://github.com/jolars/fatou/commit/ed0a30293a73281f6d5e88e9ad55041a09b41010))
- **parser:** parse the infix `$` and expression-position `$(…)` forms ([`5f04efe`](https://github.com/jolars/fatou/commit/5f04efe7b40d44bfb74b73fdc92da7a3a711ac16))
- **parser:** lex the middle dots and the minus sign as operators ([`890ef2b`](https://github.com/jolars/fatou/commit/890ef2b89e39fa9366a6a661921914fa42cb5dcf))
- **parser:** fuse the broadcast Unicode radicals ([`baa3835`](https://github.com/jolars/fatou/commit/baa3835c6736ffb9653ae7a520af9dd1a009cdb8))
- **parser:** accept a parenthesized `(:)` as an import name ([`458024b`](https://github.com/jolars/fatou/commit/458024bde090c518002b700f8d5b98d95344ae17)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** lex `$=` and the `++` operator ([`ea2635b`](https://github.com/jolars/fatou/commit/ea2635bf93437d9734e23c9394401772727825f7)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** parse labeled `break` and `continue` ([`bfbcfe3`](https://github.com/jolars/fatou/commit/bfbcfe323053a4111fd28db43f700748702cc242)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** quote a macro call ([`83d1a6e`](https://github.com/jolars/fatou/commit/83d1a6ef8410c371bf600b13d8750458b068ba70)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** accept `..` as a definable operator name ([`aad45c4`](https://github.com/jolars/fatou/commit/aad45c4f5d1fae783df030cb6a805009d9f69097)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** lex the broadcast bitshift operators ([`9de127f`](https://github.com/jolars/fatou/commit/9de127ff48ea879ce774ed81de162644f119a96c)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** name a method after a bare operator ([`7e580e7`](https://github.com/jolars/fatou/commit/7e580e731adb850e72f98982189fc52640477ebd)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** quote dotted and syntactic operators ([`c55fbba`](https://github.com/jolars/fatou/commit/c55fbba4432e4fb8353f996531bb3e4f8128d53c)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** parse wrapping arithmetic operators ([`4cc0d1b`](https://github.com/jolars/fatou/commit/4cc0d1bf328b8b940bc51f4d8292e17967e3b495)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** parse generator args after commas ([`9035b58`](https://github.com/jolars/fatou/commit/9035b58dcda17362b9578eda72db0089886f6167))
- **parser:** fill four broadcast/ternary/macro gaps ([`a59c1c9`](https://github.com/jolars/fatou/commit/a59c1c9d2cad5dd11928b06d64f9902a123b66a5)), refs [#19](https://github.com/jolars/fatou/issues/19)
- **cli:** add hidden `debug format` self-check command ([`f2ec986`](https://github.com/jolars/fatou/commit/f2ec9869eb836426d3abf3a16eb26a0abe8d7ed2))
- **lsp:** honor `fatou.toml` and editor settings ([`c2f37d4`](https://github.com/jolars/fatou/commit/c2f37d441315e68471dc5f980a0ac086ff8e0f17))

### Bug Fixes
- **formatter:** don't break a group before a huggable tail ([`214bbdb`](https://github.com/jolars/fatou/commit/214bbdb220f0e169fb49bbc062740a2f326956c5))
- **lexer:** require digit after float exponent marker ([`0989d2f`](https://github.com/jolars/fatou/commit/0989d2f82a043e0715758ef8948c8f0ae90a3ded)), closes [#31](https://github.com/jolars/fatou/issues/31)
- **parser:** accept parenthesized operator `export` items ([`f811b0d`](https://github.com/jolars/fatou/commit/f811b0dd76d5c8cdd756aead9f2d825dc7298712)), closes [#29](https://github.com/jolars/fatou/issues/29)
- **parser:** quote a literal, and end a primitive type's spec at a space ([`7772e2f`](https://github.com/jolars/fatou/commit/7772e2f593b2e7f39a1ac0463d999481fd7f4b97)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** attach a same-line docstring inside a block ([`ca510c3`](https://github.com/jolars/fatou/commit/ca510c3e924fe71a1734f5d261e7e137ecb5bc45)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** name a `var"…"` identifier in a name list ([`00af68f`](https://github.com/jolars/fatou/commit/00af68f0cf3543a74411cb45a26a7ef97fc84b66)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** accept `where` as an ordinary identifier ([`32f633d`](https://github.com/jolars/fatou/commit/32f633da9f0f0c67fb1fac06928dad11df3d8b8d)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **formatter:** keep a macro's attached argument attached ([`94adaf5`](https://github.com/jolars/fatou/commit/94adaf51da70c4c8946679eff173e051ce8411fb)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** treat a block comment as horizontal whitespace ([`ca0ec0b`](https://github.com/jolars/fatou/commit/ca0ec0b492bd9f5825c5d3430ac51ce0a7d565c0)), refs [#24](https://github.com/jolars/fatou/issues/24)
- **parser:** skip a block comment before a header ([`c8f4767`](https://github.com/jolars/fatou/commit/c8f4767e67650f4f91925ec6d6ea8ccbc2a270c3)), closes [#42](https://github.com/jolars/fatou/issues/42)
- **formatter:** drop a magic trailing comma a tail would absorb ([`1d300e1`](https://github.com/jolars/fatou/commit/1d300e1f0ece3a2f2517a9e78173c2846642008e))
- **parser:** end a keyword header at a line comment ([`3f664ea`](https://github.com/jolars/fatou/commit/3f664ea8481355d7468e885ebd2565c94ad0501f))
- **parser:** quote `$` and `var"…"` as symbols ([`2445669`](https://github.com/jolars/fatou/commit/24456690136f6d8d05f85827fa5bf79066fdd074))
- **formatter:** don't panic on multibyte char before newline ([`a34cd37`](https://github.com/jolars/fatou/commit/a34cd373617c0bd5e15e5f891e3b83af71517d52)), closes [#34](https://github.com/jolars/fatou/issues/34)
- **parser:** quote assignment-tier operators as symbols ([`caa2a5a`](https://github.com/jolars/fatou/commit/caa2a5a81a3a4fcdf22997a455648f75fee095bf)), closes [#40](https://github.com/jolars/fatou/issues/40)
- **parser:** accept keyword args after call generator ([`56f6b49`](https://github.com/jolars/fatou/commit/56f6b4998d907d10237091de54652956a0bc553b))
- **parser:** parse `:=` as assignment-tier operator ([`49dcc40`](https://github.com/jolars/fatou/commit/49dcc4051bdf6ed0bb66367c955235279f7ae0d9)), refs [#28](https://github.com/jolars/fatou/issues/28)
- **parser:** give lambda `->` asymmetric precedence ([`e3f2dcc`](https://github.com/jolars/fatou/commit/e3f2dcce42ab3f5946d0a94663aa82488392e4b7))
- **parser:** stop macro space-args at block keyword ([`dae2507`](https://github.com/jolars/fatou/commit/dae2507e7478e0effc9da1bcebdd78b20d38a20c)), closes [#39](https://github.com/jolars/fatou/issues/39)
- **parser:** quote bare dot symbol (:.) ([`3755110`](https://github.com/jolars/fatou/commit/37551107b4d85c858de685bbf58b5bbf016b8b49)), closes [#22](https://github.com/jolars/fatou/issues/22)
- **formatter:** make bare where bound idempotent ([`ba54516`](https://github.com/jolars/fatou/commit/ba5451662e39cf9a9a0686e7119a4204f3b11b1a)), closes [#20](https://github.com/jolars/fatou/issues/20)
- **parser:** accept keyword fields and end-in-index arrays ([`d9b314c`](https://github.com/jolars/fatou/commit/d9b314c21363a9810507e560e1c2ba9fcad69fe4)), closes [#19](https://github.com/jolars/fatou/issues/19)
- **parser:** accept full Julia identifier char set ([`b50399e`](https://github.com/jolars/fatou/commit/b50399e0659409b93242b9f3ea0b01af19e1f000)), closes [#17](https://github.com/jolars/fatou/issues/17)
- **parser:** end macro space-args at line comment ([`e45980f`](https://github.com/jolars/fatou/commit/e45980ff289effa87f88049b53517002a5e50881)), closes [#18](https://github.com/jolars/fatou/issues/18)
- **parser:** stop import header at closing bracket ([`a810624`](https://github.com/jolars/fatou/commit/a8106241f87968d1b79aa746b1dee629a7c3f29c))

## [0.7.0](https://github.com/jolars/fatou/compare/v0.6.0...v0.7.0) (2026-07-25)

### Features
- add `exclude` config and `--force-exclude` ([`973972b`](https://github.com/jolars/fatou/commit/973972b324cc00d3d83546f7b5fd3e64c1fb5038))
- **lint:** add `redefined-constant` ([`918bbb6`](https://github.com/jolars/fatou/commit/918bbb6c86199df156d21801fc6fc85d3dbfefbd))
- **lint:** add `call-arity` ([`856dd87`](https://github.com/jolars/fatou/commit/856dd87f062943aa04727be9201b559f27667a14))
- **lint:** add `missing-include-file` and `include-cycle` ([`b8daf2e`](https://github.com/jolars/fatou/commit/b8daf2e4a02d4fd59a94f2c428707524eeab48a7))
- **lsp:** merge workspace extensions into qualified hover ([`2d19656`](https://github.com/jolars/fatou/commit/2d19656341ba6cb17603fdace017cd9a0c60f00a))
- **lsp:** surface workspace method extensions in navigation ([`61f1e83`](https://github.com/jolars/fatou/commit/61f1e83c23db966f9940f7a6921c67713e8e4e5c))

### Bug Fixes
- guard force-exclude paths by `has_root` ([`766dc0f`](https://github.com/jolars/fatou/commit/766dc0fbe7038f265086d3c1a56b5e4336ba564c))
- **deps:** bump `brace-expansion` to patched versions ([`86222e2`](https://github.com/jolars/fatou/commit/86222e2687c43d974ccbd7214f83eff848b35aae))

## [0.6.0](https://github.com/jolars/fatou/compare/v0.5.0...v0.6.0) (2026-07-20)

### Features
- **parser:** accept unicode operators as call names ([`e5358e2`](https://github.com/jolars/fatou/commit/e5358e2fa101fa74b5d8deddfb2248ada420cf32))
- **lint:** add `noteq-definition` rule ([`ff4ce14`](https://github.com/jolars/fatou/commit/ff4ce140fd212183497390395d10851e46a3e19d))
- **lsp:** prefer active document in analysis dispatch ([`39fd80c`](https://github.com/jolars/fatou/commit/39fd80c416ebe7be37ca82a971821d1e225a504c))
- **lsp:** add document links for `include` paths ([`92bf21f`](https://github.com/jolars/fatou/commit/92bf21f262f86c991f98edc27d8c22432e9ccbe0))
- **lint:** add `module-shadows-parent` rule ([`c35f311`](https://github.com/jolars/fatou/commit/c35f311d0a899dcd6d21999b22967ff4eee9ec67))
- **lint:** add `constant-condition` rule ([`b973b82`](https://github.com/jolars/fatou/commit/b973b8202aa51535fdbab77d208818dfe344ac22))
- **lint:** add `break-outside-loop` rule ([`97cfb4b`](https://github.com/jolars/fatou/commit/97cfb4b85f6e7ec3e97be35ff94a435a525440e4))
- **lsp:** return all methods in go-to-definition ([`491b12d`](https://github.com/jolars/fatou/commit/491b12d29ec02b36d9cf3f1a13f02f3ddf7e121f))
- **lsp:** add type hierarchy support ([`b8bb87d`](https://github.com/jolars/fatou/commit/b8bb87dc97d315a3079dc169858c79bc3f658df1))
- **lsp:** add call hierarchy support ([`d90e7d3`](https://github.com/jolars/fatou/commit/d90e7d3cfaf25677b686db1f08616189b3c1e80e))
- **lsp:** classify semantic tokens with resolved names ([`d243093`](https://github.com/jolars/fatou/commit/d243093a8523f9d4423e6e5b9bf1ef76b237ab02))
- **lint:** add `undefined-name` rule ([`fa0b588`](https://github.com/jolars/fatou/commit/fa0b5887243bf84ae293a90e0338f69d3daa37c9))
- **lsp:** pull diagnostics with push fallback ([`313a675`](https://github.com/jolars/fatou/commit/313a67567b69f58f155906a9e67159b1d3c41f5a))
- **lsp:** add quick-fix code actions for lint findings ([`49941ce`](https://github.com/jolars/fatou/commit/49941ce113d0a3d49d19ffc28b12d1134c577d13))
- **lsp:** publish lint findings as diagnostics ([`e351d51`](https://github.com/jolars/fatou/commit/e351d51b877180a39b71a2d9e4d4968713f13cab))
- **lint:** add `unused-argument` rule ([`6aa7d14`](https://github.com/jolars/fatou/commit/6aa7d144d89fd3a26d542964977cf811fab3a822))
- **lint:** add `nothing-comparison` rule ([`4233667`](https://github.com/jolars/fatou/commit/4233667550c64db9cf7d2a0ae6c4690ab2d760ad))
- **lint:** stamp severity in the engine, not the rule ([`65bdf5c`](https://github.com/jolars/fatou/commit/65bdf5c3f0f18a576762e240d665f7a059afc6ca))
- **lsp:** support `workspace/didChangeWatchedFiles` ([`e5a797e`](https://github.com/jolars/fatou/commit/e5a797eb94b9617405008b8e0737cd682f900df5))
- **lsp:** honor all workspace folders from initialize ([`1c68541`](https://github.com/jolars/fatou/commit/1c6854168305b9615f3f495961e6a6ddfcd6e40d))
- **resolve:** key workspace occurrences by dev package ([`59d0b5d`](https://github.com/jolars/fatou/commit/59d0b5d36263ddfff7a0eb6f24054e61a72a882f))
- **lsp:** resolve host modules from the project graph ([`fe7d887`](https://github.com/jolars/fatou/commit/fe7d88716582736881c13b5080bf3cb03e584332))
- **lsp:** add include graph and its diagnostics ([`afc2cca`](https://github.com/jolars/fatou/commit/afc2ccad0e8802ac45eb248d6054f4fd645ef228))
- **lsp:** attribute file-internal nested modules ([`1cf89c5`](https://github.com/jolars/fatou/commit/1cf89c591fbe4ef21903f57aae7140cfe3d29ac4))
- **lsp:** resolve workspace files against their host module ([`6fc5483`](https://github.com/jolars/fatou/commit/6fc54831ee82a438204b826f7cc7d850201fa2b7))
- **lsp:** revert closed member files to disk ([`04b8862`](https://github.com/jolars/fatou/commit/04b8862204ea51ae655c29e0db265c40481b3f70))
- **lsp:** cross-file rename for workspace symbols ([`60e9557`](https://github.com/jolars/fatou/commit/60e9557798d23ad4872ef294432d7e267ac7ca6f))
- **lsp:** cross-file references for workspace symbols ([`df3c0c7`](https://github.com/jolars/fatou/commit/df3c0c7686257782bbd35e69557f5dab5f7ab4b2))
- **lsp:** aggregate workspace reverse-occurrence index ([`cdc68a1`](https://github.com/jolars/fatou/commit/cdc68a19619ddebaf9d52083ac6414c52f3c719a))
- **lsp:** per-file reverse-occurrence projection ([`e4da58c`](https://github.com/jolars/fatou/commit/e4da58c39e084e19b075b8a9312028281ef5a571))
- **lsp:** seed workspace member files as salsa inputs ([`d5d76a5`](https://github.com/jolars/fatou/commit/d5d76a507411ef185c81ba90f0a8e876883ec9e0))
- **index:** record package member files in harvest ([`ab20b3c`](https://github.com/jolars/fatou/commit/ab20b3cf971864bca30ba156aa5039f7c4f8a6a5))
- **lsp:** workspace/symbol over the dev package ([`acf777b`](https://github.com/jolars/fatou/commit/acf777bf19bd9a58158153cb028d65f14f5976bb))
- **config:** add line-ending format option ([`52f9b50`](https://github.com/jolars/fatou/commit/52f9b508feb9622e4675044d6880c1b2dab7488b))
- **config:** deprecate snake_case format keys ([`3cb9c21`](https://github.com/jolars/fatou/commit/3cb9c21c77fe9f1d261ff5848922e7585401757d))
- **lsp:** index workspace package for cross-file nav ([`3aa7ff1`](https://github.com/jolars/fatou/commit/3aa7ff1862fd10c121b8f6c3d38ff8749686ab09))
- **lsp:** textDocument/rename and prepareRename ([`670102d`](https://github.com/jolars/fatou/commit/670102dcba9f6a75cbd6b306eed0eebde90c38dd))
- **lsp:** textDocument/references and documentHighlight ([`471637b`](https://github.com/jolars/fatou/commit/471637b6b10244e5d647297a26864310ed3e5b6c))
- **lsp:** textDocument/definition ([`11533eb`](https://github.com/jolars/fatou/commit/11533ebbe05defb990201ece0128e8115a64b382))
- **lsp:** textDocument/signatureHelp ([`320898b`](https://github.com/jolars/fatou/commit/320898b907b820e0453f5ba114dafc9f462b0e4b))
- glob-pattern discovery and parallel file processing ([`bf43fd9`](https://github.com/jolars/fatou/commit/bf43fd9964eda4eeaefb176e559b6d29a18ca4a3))
- **lsp:** textDocument/hover ([`93b1da9`](https://github.com/jolars/fatou/commit/93b1da9655ab92d9ead1c6226cf0300470770fe0))
- **lsp:** completion and completionItem/resolve ([`5883a99`](https://github.com/jolars/fatou/commit/5883a996caf5fda611826bed876f2b78295f762a))
- **resolve:** shared name-resolution/masking order ([`98cc5c5`](https://github.com/jolars/fatou/commit/98cc5c5ed2cd530d06ca45c77ce8ac22eecbf157))
- **index:** Base/stdlib system index from the Julia install ([`fa62bfd`](https://github.com/jolars/fatou/commit/fa62bfd7f1d1ccc478d93bb584d5548840962acb))
- **parser:** continue export/public lists across comments ([`c5fdc93`](https://github.com/jolars/fatou/commit/c5fdc939942535887a7b0a8297ca47e537404aa2))
- **index:** harvest package API into a library index ([`102867d`](https://github.com/jolars/fatou/commit/102867d62960189b0080c0e6e6b617cdaf9e0c0f))
- **env:** resolve active Julia environment ([`4ea0092`](https://github.com/jolars/fatou/commit/4ea009245584caa891d4386b0a6a69aa8b6f7436))
- **ast:** build out typed AST interface ([`f7e4597`](https://github.com/jolars/fatou/commit/f7e45977ca90e4fa652d828cf17a7b8cdd9db9f9))
- **incremental:** range-free firewall queries ([`bd3009b`](https://github.com/jolars/fatou/commit/bd3009b9fd53f9a15ff935399d864f5330f6889e))
- **linter:** warn on unknown rule IDs in select/ignore ([`9e85dd7`](https://github.com/jolars/fatou/commit/9e85dd72d43d1929c2723762187c015318c5b98e))

### Bug Fixes
- **lsp:** make document-link server test portable to Windows ([`7c9355a`](https://github.com/jolars/fatou/commit/7c9355a067e7233e7cea28c01c5de23b440bc3e7))
- **lsp:** make document-link tests portable to Windows ([`5416571`](https://github.com/jolars/fatou/commit/5416571f6fa1bf6079100a70a58badcd790ae3c6))
- **lsp:** keep driveless Windows URI paths rooted ([`339d87a`](https://github.com/jolars/fatou/commit/339d87ab398def3d6f6f4a6558887f61f424b214))
- **semantic:** record deep qualified macro reads ([`f903b2e`](https://github.com/jolars/fatou/commit/f903b2e19468a7c5ff6f71dfeea2cc2f07571916))
- **test:** build valid `file:` URIs on Windows ([`f807eee`](https://github.com/jolars/fatou/commit/f807eee0b9284e14dbb493707c170da184fd0cf3))
- **test:** use `julia.exe` in fake install on Windows ([`fa0ce3c`](https://github.com/jolars/fatou/commit/fa0ce3c36ac3f80b33abbee4fa447e573b262e99))

### Performance Improvements
- **lint:** precompute node-dispatch table in `ResolvedRules` ([`82432ce`](https://github.com/jolars/fatou/commit/82432ce1319e231a321fe1e97326c5045657a316))
- **lsp:** skip no-op library write on save ([`31b4fd5`](https://github.com/jolars/fatou/commit/31b4fd5c111ce7f94acbbd163bb108610a4a2fb3))

## [0.5.0](https://github.com/jolars/fatou/compare/v0.4.0...v0.5.0) (2026-07-08)

### Features
- **bench:** warm-loop benchmarks vs Runic and JuliaFormatter ([`ca74f85`](https://github.com/jolars/fatou/commit/ca74f859c0f533c1f85a15dca50f21b024febd32))
- **linter:** annotate-snippets pretty diagnostics ([`73f59df`](https://github.com/jolars/fatou/commit/73f59df0b0271f88d1ea702405ffd46dae094b14))
- **linter:** autofix engine and `lint --fix` ([`514b024`](https://github.com/jolars/fatou/commit/514b024867174d660fb302108fd6f25fb74f9f72))
- **linter:** one-pass rule engine and first rules ([`6b062e4`](https://github.com/jolars/fatou/commit/6b062e45f31c6fe9981c5e541aa00e2cc40403c5))
- **semantic:** import model and qualified reads ([`8e33217`](https://github.com/jolars/fatou/commit/8e332170e8714de7e50a1a1dd41bbba4b9a31bec))
- **semantic:** salsa semantic_model query ([`6bce197`](https://github.com/jolars/fatou/commit/6bce1977ab7175fd3d67ce6015c13cc17921cbe7))
- **semantic:** declarations, structs, and modules ([`61ccf82`](https://github.com/jolars/fatou/commit/61ccf826ba7ef8dbf1ec98c6e169c3c3b65be0cf))
- **semantic:** block scopes ([`14fd663`](https://github.com/jolars/fatou/commit/14fd6632f96f498ba103c49a88eecc076f06548e))
- **semantic:** function scopes and parameters ([`26397cc`](https://github.com/jolars/fatou/commit/26397cc9c93cf7a29999a4acda5fb29102f6ec88))
- **semantic:** scope and binding arenas ([`119996e`](https://github.com/jolars/fatou/commit/119996e1cfed97f95a8743dd9d8486551aec7323))
- **lsp:** semantic tokens ([`eb35c71`](https://github.com/jolars/fatou/commit/eb35c7169e26fdbb3fa494e6d5a97ee4b7108d7d))
- **lsp:** range formatting ([`500ffb4`](https://github.com/jolars/fatou/commit/500ffb44cddd4099d2c4d1dc1a174ec50e921424))
- **lsp:** selection ranges ([`5859666`](https://github.com/jolars/fatou/commit/5859666724d0dabd7c5f28da14738209c4fee489))
- **lsp:** folding ranges ([`368dbd2`](https://github.com/jolars/fatou/commit/368dbd2f8dbfb89c0d8ac5ab5e089f6bfa84d9dd))
- **lsp:** document symbols ([`eb88b9e`](https://github.com/jolars/fatou/commit/eb88b9e0b138f05e22fd5deca25a10691d46885b))
- **lsp:** negotiate position encoding ([`e3c90dd`](https://github.com/jolars/fatou/commit/e3c90dd319c984b826e3b8efea0c710b60f9e8d3))
- **lsp:** incremental document sync ([`b892ad2`](https://github.com/jolars/fatou/commit/b892ad2c96b7bff9c75b44f008e31ab9f4d4a85b))
- **parser:** space-sensitive macro space-form args ([`38471f5`](https://github.com/jolars/fatou/commit/38471f55ba89c7bb4961edcc7eeb6bb56b50baa2))
- **parser:** splat after bracket-closing operand ([`4c6cdb7`](https://github.com/jolars/fatou/commit/4c6cdb7033924c61bba33b2dac9bd6541396ad95))
- **lsp:** threaded server with dedicated analysis thread ([`c467505`](https://github.com/jolars/fatou/commit/c4675051217f020872d60567d7160a37037f0350))
- **formatter:** pack broadcast .^ tight like ^ ([`015c4a0`](https://github.com/jolars/fatou/commit/015c4a05c9391447cb6b184cc2c2c622b68cea92))
- **formatter:** double-indent broken for-binding continuation ([`2a25800`](https://github.com/jolars/fatou/commit/2a25800a8431a094e0111f3bebf044b263fd5c74))
- **formatter:** double-indent broken control-flow conditions ([`149ecb3`](https://github.com/jolars/fatou/commit/149ecb396f918f27ef129eb6fef83b8c46dd1db9))
- **formatter:** break fluent method chains at the dots ([`00a7f07`](https://github.com/jolars/fatou/commit/00a7f07975d0cd1f6da2a6be323793a6cfa26ce2))
- **formatter:** normalize and force-flat interpolations ([`87e48f1`](https://github.com/jolars/fatou/commit/87e48f16ee21c3c2f704aa6e46fa73a179edd468))
- **formatter:** break bracescat subject under an index ([`e918b32`](https://github.com/jolars/fatou/commit/e918b32647b354bc12b48567488f8d411e81a7ca))
- **formatter:** reflow bracescat via matrix rules ([`1438661`](https://github.com/jolars/fatou/commit/1438661bf8249f95ddc92de764147030941fa4b7))
- **formatter:** snug splat operator to its operand ([`7a286e2`](https://github.com/jolars/fatou/commit/7a286e2bc1cca22440db0bb8b042d23350aa5e4c))
- **formatter:** reflow let binding lists width-first ([`3bbc07d`](https://github.com/jolars/fatou/commit/3bbc07dfc85bd3e137e8bea97fce8d1d742e653d))
- **parser:** wrap every let binding as its own node ([`858441c`](https://github.com/jolars/fatou/commit/858441c834695d5158afb33ead435f96f41da061))
- **formatter:** reflow import/export lists width-first ([`5b48009`](https://github.com/jolars/fatou/commit/5b4800999f3d01c1d4cef952892f524990447266))
- **formatter:** reflow bare tuples width-first ([`44ee81b`](https://github.com/jolars/fatou/commit/44ee81b83580307c5c9a8919b807d7396dcf9c48))
- **formatter:** hug trailing chained pairs ([`7409c00`](https://github.com/jolars/fatou/commit/7409c002f30a01e71b78232d495f7577465f8de4))
- **formatter:** break paren index subject at parens ([`4fea68d`](https://github.com/jolars/fatou/commit/4fea68d5528dc6626e1e5d2f58831b80cdc462e4))
- **parser:** lex left-arrow operator `<--` family ([`2643498`](https://github.com/jolars/fatou/commit/2643498962c918ea09bd3edb27c36702ecd618cf))
- **parser:** parse newline-broken braces comprehension ([`f4f9113`](https://github.com/jolars/fatou/commit/f4f9113f29a27539c4da3cb6f7164a9006899f23))
- **formatter:** break comprehension index subjects first ([`075e0a8`](https://github.com/jolars/fatou/commit/075e0a80d9035935e1f905100ab4f7c55e14e684))
- **formatter:** break name-rooted index chains subject-first ([`32fb24f`](https://github.com/jolars/fatou/commit/32fb24f697ce4bb498e38af7f60fc64a90c9c3ac))
- **formatter:** hug trailing pair values through `=>` ([`f1363da`](https://github.com/jolars/fatou/commit/f1363da8fc0aa1f3af4d0944591ecd6adc0c9965))
- **formatter:** break arrow-pair tier chains uniformly ([`da4e88c`](https://github.com/jolars/fatou/commit/da4e88c2deb916ed382ea3ec8bd09c26e6e2de28))
- **formatter:** yield hug and params subjects first ([`1b0ea59`](https://github.com/jolars/fatou/commit/1b0ea5989155d5a8bc04ae5be78c4228ef2da5b8))
- **formatter:** break chained index subject first ([`c7966a2`](https://github.com/jolars/fatou/commit/c7966a28edd23ec488f2fce9f8892ff174106c6f))
- **formatter:** hug trailing kwarg values and elements ([`ae30353`](https://github.com/jolars/fatou/commit/ae30353bdd48498699815ccb35579255cd7dddcd))
- **formatter:** break call subject before its index ([`486c9ca`](https://github.com/jolars/fatou/commit/486c9ca3b0bfc3a0645e7cd31ba4a5de01c60c7b))
- **formatter:** break collection subject before its index ([`38ddd40`](https://github.com/jolars/fatou/commit/38ddd40db611361eb454eb458f49c95429c4d655))
- **formatter:** explode when a hug prefix overflows ([`e7c0e41`](https://github.com/jolars/fatou/commit/e7c0e41864ea3bf74ac1ce2ae325f57eb2775af4))
- **formatter:** hug a trailing bracket argument ([`9ea2e38`](https://github.com/jolars/fatou/commit/9ea2e387e0e400050e27f7c522b5d1371a7915fe))
- **formatter:** flatten mixed same-precedence chains ([`7bff2ad`](https://github.com/jolars/fatou/commit/7bff2adf2d02d06022874c6b0c652d8214750ec5))
- **parser:** treat `macro` as keyword name ([`a6a592c`](https://github.com/jolars/fatou/commit/a6a592c0db3682c77ca9df6d916650753b6c3e19))
- **parser:** continue comma lists across newlines ([`983c535`](https://github.com/jolars/fatou/commit/983c535020906ef5138f844163728e92b9c508be))
- **formatter:** flatten same-operator chain breaks ([`ff7465b`](https://github.com/jolars/fatou/commit/ff7465bcbd06954de23578a28910d3ea0529c9ad))
- **parser:** lex compound shift and op-assign tokens ([`85f05a8`](https://github.com/jolars/fatou/commit/85f05a8ebf2d288dbcb10bcbc05e353f7ad33071))
- **formatter:** continuation-aware fit for group breaking ([`5baca04`](https://github.com/jolars/fatou/commit/5baca04e0fc2fc908181cd2ff1da913e98462fc9))

### Bug Fixes
- **linter:** surface parse diagnostics in lint output ([`dc72e5e`](https://github.com/jolars/fatou/commit/dc72e5e6f4512ab8fba5a72bb70c9b4131266b77))
- **parser:** report unclosed paren with empty interior ([`476acbd`](https://github.com/jolars/fatou/commit/476acbd5bbb665160eb7013c2f0bde29e264cfa0))

## [0.4.0](https://github.com/jolars/fatou/compare/v0.3.0...v0.4.0) (2026-07-02)

### Features
- add VSCODE and OSVX extensions ([`c9af19b`](https://github.com/jolars/fatou/commit/c9af19bcb13f097fe149720041475c7947f9cceb))
- **formatter:** width-driven paren-block break ([`5905ed2`](https://github.com/jolars/fatou/commit/5905ed2554eaf4a9559182b8190f74e6a5c9e8a6))
- **formatter:** break the semicolon keyword tail ([`7d33a5b`](https://github.com/jolars/fatou/commit/7d33a5bf2750e4229b6940b7d25227083e14d9fe))
- **formatter:** reflow source-multiline comprehensions ([`cbeaa25`](https://github.com/jolars/fatou/commit/cbeaa252de4e5b54c131d5fdfc1e31340cb8cbe9))
- **formatter:** reflow comprehensions and generators ([`deb0df3`](https://github.com/jolars/fatou/commit/deb0df3520f7571887144dae5fe900f73d8e1259))
- **formatter:** snug unary prefix operators ([`d04276d`](https://github.com/jolars/fatou/commit/d04276dd980dbf464c5991b52583d8a8f90a81ae))
- **formatter:** normalize macro-call spacing ([`f0fdd0a`](https://github.com/jolars/fatou/commit/f0fdd0aa17d670810cb72e01c1d9d2f66b3dc6e0))
- **formatter:** normalize type-decl whitespace ([`b62b197`](https://github.com/jolars/fatou/commit/b62b19791e8c3779204d005eac459ab3ee681896))
- **cli:** add manpages and completion ([`f1b9866`](https://github.com/jolars/fatou/commit/f1b986618943dc8dc8cc4283f000fb2575a186f7))

## [0.3.0](https://github.com/jolars/fatou/compare/v0.2.0...v0.3.0) (2026-07-01)

### Features
- **formatter:** empty-body inline fold for if/try/do ([`8912b64`](https://github.com/jolars/fatou/commit/8912b64b19c3a9fe8dd879627d099f6bd145acd2))
- **formatter:** width-driven comparison and arrow ([`662331d`](https://github.com/jolars/fatou/commit/662331d5f33f2f7522784b65ee746bb4a565cfd9))
- **formatter:** width-driven ternary reflow ([`58e5336`](https://github.com/jolars/fatou/commit/58e53364ad13270084eca4b7d50400d4b2ed6b48))
- **formatter:** width-driven binary continuation ([`34c3e16`](https://github.com/jolars/fatou/commit/34c3e16a3b034b7449e9ee874c315c3288c82be1))
- **formatter:** width-driven parenthesized reflow ([`3903b5f`](https://github.com/jolars/fatou/commit/3903b5fe9ad655c4092a65bddbbd2ee39e8c95fb))
- **formatter:** reflow top-level semicolon joins ([`463c9de`](https://github.com/jolars/fatou/commit/463c9dec18cb67a93dc933678891090a20bb5970))
- **formatter:** reflow top-level blank lines ([`e556bfd`](https://github.com/jolars/fatou/commit/e556bfd97b974ccb57e748d44f383a520bf7ce9a))
- **formatter:** inline empty bodies across blocks ([`d61784f`](https://github.com/jolars/fatou/commit/d61784f5a0dca9721a35971b745355836e39f0fe))

## [0.2.0](https://github.com/jolars/fatou/compare/v0.1.0...v0.2.0) (2026-06-30)

### Features
- **formatter:** collapse empty struct bodies inline ([`79f776d`](https://github.com/jolars/fatou/commit/79f776d01c734704c8578eb109d14844c2568600))
- **formatter:** default indent to 4 spaces ([`c552607`](https://github.com/jolars/fatou/commit/c552607ead8bf8e99f8571befd736ef8ba6889f0))
- **formatter:** reflow block-body statement separators ([`d73ac02`](https://github.com/jolars/fatou/commit/d73ac025376664e8fb405ac76165a4c49411dbc7))
- **formatter:** reflow comment-bearing matrices ([`845c7c4`](https://github.com/jolars/fatou/commit/845c7c4774f17eca00df52ffd8c1de63373b95e2))
- **build:** add flake ([`5319a0a`](https://github.com/jolars/fatou/commit/5319a0a92af09e6153e3715cda01abd89de59371))
- **formatter:** explode comment-bearing brackets ([`dbd0dcd`](https://github.com/jolars/fatou/commit/dbd0dcd59123e2efa49b2a9df0046776280d3426))
- **formatter:** width-driven matrix reflow ([`8c41393`](https://github.com/jolars/fatou/commit/8c41393f623cdfe9e6223ec93d7ef09589e9483b))
- **formatter:** reflow function bodies, drop return guard ([`b04bfd6`](https://github.com/jolars/fatou/commit/b04bfd69730aa6baf84fc2a2c08c7811916cb2e5))
- **formatter:** width-driven reflow for collections ([`a6fe509`](https://github.com/jolars/fatou/commit/a6fe50932079ce77479485c6d23a1690d61002f6))
- **formatter:** width-driven reflow for call arg lists ([`2d3003d`](https://github.com/jolars/fatou/commit/2d3003df509d8b7eff858d87f880ab36fa06fd11))
- **formatter:** strip blank lines inside broken parens ([`8a2316f`](https://github.com/jolars/fatou/commit/8a2316f67d8ac7c0fb05ec40caaf6dbe13ae8a2e))
- **formatter:** share ternary indent across a nest ([`091ea4d`](https://github.com/jolars/fatou/commit/091ea4dd073ddd47f07f4c2613a01085079bede3))
- **formatter:** break multi-line parenthesized expressions ([`bbca7b5`](https://github.com/jolars/fatou/commit/bbca7b56ebb9411cfffbb572e48b4a1324e9ec1a))
- **formatter:** indent broken binary continuations ([`5394ca1`](https://github.com/jolars/fatou/commit/5394ca11f55076bbf8516e35c924a62ee212dfb2))
- **formatter:** lay out do-block bodies ([`bbe9dfa`](https://github.com/jolars/fatou/commit/bbe9dfa17b5d68cb91eb6e4343d53ecd33954ccc))
- **formatter:** reshape return-ending function bodies ([`f3f26fc`](https://github.com/jolars/fatou/commit/f3f26fc8fa3598820f30cd6ed59eecfb1ceb20f1))
- **formatter:** indent multi-line ternary continuation ([`846e7c7`](https://github.com/jolars/fatou/commit/846e7c777e3bf78f1c0f8bbe013757572d054e5d))
- **formatter:** normalize abstract/primitive type spacing ([`fcbc921`](https://github.com/jolars/fatou/commit/fcbc9210b5a6f817d84a1f5694e10f66e6cef04e))
- **formatter:** indent module bodies conditionally ([`6d42686`](https://github.com/jolars/fatou/commit/6d4268638d9392ca72093c3a8c76124dca8695c2))
- **formatter:** indent struct field bodies ([`be6265c`](https://github.com/jolars/fatou/commit/be6265cc86079ad599fdcf3c89b0091be928c912))
- **formatter:** preserve block comments in brackets, matrices ([`70f86a6`](https://github.com/jolars/fatou/commit/70f86a6deb44352e146271c232371f2afe2119dd))
- **formatter:** preserve block comments in block bodies ([`c3e4dbc`](https://github.com/jolars/fatou/commit/c3e4dbc0948a534ea0ae102ab2d14223a5e29825))
- **formatter:** preserve comments in brackets, matrices ([`8ef42d3`](https://github.com/jolars/fatou/commit/8ef42d3c2b8f8cf7a958bd04ee13472034bb0faf))
- **formatter:** preserve trailing comments in block bodies ([`6c8fa01`](https://github.com/jolars/fatou/commit/6c8fa01e446a1014f97b5d5506b26d74348f72e2))
- **formatter:** preserve own-line comments in block bodies ([`8be41e1`](https://github.com/jolars/fatou/commit/8be41e111b56095e25e1297fb49909cf8cc927e0))
- **formatter:** indent if/try branch bodies ([`484675e`](https://github.com/jolars/fatou/commit/484675e7b8aa871df2de61aa91755a40df2f8c7c))
- **parser:** parse one-line for-loop body into block ([`6f75cb3`](https://github.com/jolars/fatou/commit/6f75cb32a4bc6afb55d2185dc2eaf87303083c12))
- **formatter:** indent while/for loop bodies ([`3f8258b`](https://github.com/jolars/fatou/commit/3f8258b63c0f3aacd61b09c7e8c4eaf219c2f4ac))
- **formatter:** indent let block bodies ([`fe230d8`](https://github.com/jolars/fatou/commit/fe230d8fe96e84f8838657c74959253b7c5138dd))
- **formatter:** indent begin/quote block bodies ([`45643bc`](https://github.com/jolars/fatou/commit/45643bcd1fdc8c04317000d44fe8db5c757a9cac))
- **formatter:** normalize for-binding iteration to in ([`bc2b5b5`](https://github.com/jolars/fatou/commit/bc2b5b5d221af6b32a016c7ccb74677641b7e9b2))
- **formatter:** space semicolon-block separators ([`492420e`](https://github.com/jolars/fatou/commit/492420efe725a782d7e5f83ead67e1b0e22b23df))
- **formatter:** strip parenthesized-expression padding ([`c33b67b`](https://github.com/jolars/fatou/commit/c33b67bf3f0754a77b8892bba158d94b4869e04c))
- **formatter:** space named-tuple element commas ([`b5418b7`](https://github.com/jolars/fatou/commit/b5418b7b42eec7053ddf82338a48901d0064233d))
- **formatter:** trim trailing whitespace ([`9a1188b`](https://github.com/jolars/fatou/commit/9a1188b8b33b1e0208ac1cf111d3ce5ca4c7a611))
- **formatter:** space export/public name lists ([`900b9dc`](https://github.com/jolars/fatou/commit/900b9dc1628d2ef322e1d9221fdc9abbf94a06d6))
- **formatter:** zero-pad hex integer literals ([`15553f7`](https://github.com/jolars/fatou/commit/15553f7526b173603f734f8a8b406c55ac88de46))
- **formatter:** normalize float literals ([`b80d81d`](https://github.com/jolars/fatou/commit/b80d81ddf46df2800ea4a443b3f1a62b5699dbce))
- **formatter:** normalize where-clause braces ([`e860d95`](https://github.com/jolars/fatou/commit/e860d9519a1561e10103e42035fb2c530176b7c8))
- **parser:** nest global/local multiple assignment ([`93e3d28`](https://github.com/jolars/fatou/commit/93e3d28bcad68419cdfb4ee4cdb7a8b9898fe3c3))
- **formatter:** normalize using/import comma lists ([`b8069c6`](https://github.com/jolars/fatou/commit/b8069c634cfddf35a27eb96e21d04c0c06379fbd))
- **formatter:** normalize global/local comma name lists ([`5219fbc`](https://github.com/jolars/fatou/commit/5219fbc038a4b18b221895cc36164dd05bcceaa0))
- **formatter:** normalize bare-tuple comma spacing ([`1a6ebb0`](https://github.com/jolars/fatou/commit/1a6ebb0710006dbeac420dd3768a1418d60d6858))
- **formatter:** normalize keyword-statement spacing ([`ce00548`](https://github.com/jolars/fatou/commit/ce0054818467c404c31c174cbd276be2e168254e))
- **formatter:** normalize curly type-param padding ([`2be0c99`](https://github.com/jolars/fatou/commit/2be0c99b175d48ad35f20bfa76aacd9371668c6a))
- **parser:** add left-division `\` operator family ([`f63417a`](https://github.com/jolars/fatou/commit/f63417a7718801d5e727147baa73be0ced25c2f2))
- **formatter:** normalize ternary spacing ([`0c7387b`](https://github.com/jolars/fatou/commit/0c7387ba888fe9eefc875f5b6e7ef20747b5e892))

### Bug Fixes
- **parser:** stop prefix operators at significant newline ([`c67e25f`](https://github.com/jolars/fatou/commit/c67e25fda391f8c379b86bcc6ed6ccf5070140b9))
- **formatter:** keep field-access dot tight ([`cb3003c`](https://github.com/jolars/fatou/commit/cb3003c345e30f64132403835eeb1fcdcf38db3f))

# Changelog

## [1.0.2](https://github.com/jolars/fatou/compare/fatou-formatter-v1.0.1...fatou-formatter-v1.0.2) (2026-12-29)

### Dependencies

- updated crates/fatou-parser to v1.0.2

## [1.0.1](https://github.com/jolars/fatou/compare/fatou-formatter-v1.0.0...fatou-formatter-v1.0.1) (2026-12-18)

### Bug Fixes

- **formatter:** reflow semicolon-prefixed named tuples ([`b3a4c33`](https://github.com/jolars/fatou/commit/b3a4c33a27a3b988e34d11de862b30e64bed1d61))

### Dependencies

- updated crates/fatou-parser to v1.0.1

## [1.0.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.10.0...fatou-formatter-v1.0.0) (2026-12-09)

### Breaking changes

- **formatter:** narrow the supported formatting API ([`5251fea`](https://github.com/jolars/fatou/commit/5251fea21225d3628fbce5db95274345d8d9b700))
- **formatter:** validate range formatting selections ([`1312367`](https://github.com/jolars/fatou/commit/131236788f40a386c2609daaff67738e49821202))

### Features

- **formatter:** add options builders and a CST integration module ([`8fefad2`](https://github.com/jolars/fatou/commit/8fefad2b9359373b009c0a543b92098932c1ace5))

### Bug Fixes

- **formatter:** narrow the supported formatting API ([`5251fea`](https://github.com/jolars/fatou/commit/5251fea21225d3628fbce5db95274345d8d9b700))
- **formatter:** validate range formatting selections ([`1312367`](https://github.com/jolars/fatou/commit/131236788f40a386c2609daaff67738e49821202))

### Dependencies

- updated crates/fatou-parser to v1.0.0

## [0.10.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.9.0...fatou-formatter-v0.10.0) (2026-11-30)

### Features

- **formatter:** verify formatting from existing parses ([`76f90ba`](https://github.com/jolars/fatou/commit/76f90bae427d6ec7ba85d69cfb6f39418c735ac9))
- **formatter:** sort explicit import names ([`a9676c9`](https://github.com/jolars/fatou/commit/a9676c972d889464763b244f971d9ec4a567794b))

### Bug Fixes

- **formatter:** sort selectors after an import keyword newline ([`91f23d0`](https://github.com/jolars/fatou/commit/91f23d0bc4cd76a8ee427544abe8488b48c760dc)), fixes [#151](https://github.com/jolars/fatou/issues/151)

### Dependencies

- updated crates/fatou-parser to v0.10.1

## [0.9.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.8.0...fatou-formatter-v0.9.0) (2026-11-18)

### Features

- support Julia syntax editions ([`ab70875`](https://github.com/jolars/fatou/commit/ab708758b22519dd6ab7f3d940132cb277c27f6b))

### Bug Fixes

- **formatter:** preserve nested macro argument scope ([`eb895de`](https://github.com/jolars/fatou/commit/eb895dea44df771c07b7ebb1bd7509911755c2c2))
- **formatter:** fence macros before clauses and commas ([`dc5f516`](https://github.com/jolars/fatou/commit/dc5f516a96acda8f7aa96dd3ec6dc458454ae813))
- **formatter:** fence macros before operators ([`7863274`](https://github.com/jolars/fatou/commit/78632748aa8919915656cc32d6c2d6605303f809))

### Dependencies

- updated crates/fatou-parser to v0.10.0

## [0.8.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.5...fatou-formatter-v0.8.0) (2026-11-07)

### Features

- **formatter:** trim block boundary blank lines ([`f7a98d1`](https://github.com/jolars/fatou/commit/f7a98d1fa9b12e131f70a972bd8ae670a8ba6052)), closes [#140](https://github.com/jolars/fatou/issues/140)

### Bug Fixes

- **formatter:** keep short-circuit guards attached ([`04f9dd0`](https://github.com/jolars/fatou/commit/04f9dd03a3848c154e2059265ea1ec4b1e5e2c6e)), fixes [#139](https://github.com/jolars/fatou/issues/139)

## [0.7.5](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.4...fatou-formatter-v0.7.5) (2026-10-29)

### Dependencies

- updated crates/fatou-parser to v0.9.0

## [0.7.4](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.3...fatou-formatter-v0.7.4) (2026-10-20)

### Dependencies

- updated crates/fatou-parser to v0.8.2

## [0.7.3](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.2...fatou-formatter-v0.7.3) (2026-09-29)

### Dependencies
- updated crates/fatou-parser to v0.8.1

## [0.7.2](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.1...fatou-formatter-v0.7.2) (2026-09-21)

### Bug Fixes
- **formatter:** avoid commas after loop control ([`77fbc31`](https://github.com/jolars/fatou/commit/77fbc31abc18bb9ae7293d34259b27637b239489)), fixes [#110](https://github.com/jolars/fatou/issues/110)

## [0.7.1](https://github.com/jolars/fatou/compare/fatou-formatter-v0.7.0...fatou-formatter-v0.7.1) (2026-09-15)

### Bug Fixes
- **formatter:** Fixes missing indentation on comment in keyword argument list ([`3c3d5f7`](https://github.com/jolars/fatou/commit/3c3d5f72b4667ee161a3205e644ced001c28ed9d))
- **formatter:** Formats nested kwargs correctly ([`2effe78`](https://github.com/jolars/fatou/commit/2effe784349fefaa8bd96171f7f393eede919d2a))

### Dependencies
- updated crates/fatou-parser to v0.8.0

## [0.7.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.6.0...fatou-formatter-v0.7.0) (2026-09-10)

### Features
- **cli:** add safe formatting mode ([`150ea3d`](https://github.com/jolars/fatou/commit/150ea3df9a3b5847138256b76cef7245445cf984)), closes [#93](https://github.com/jolars/fatou/issues/93)
- **formatter:** add verified formatting ([`874cf57`](https://github.com/jolars/fatou/commit/874cf57ceb09609670fab5054693cd951c62d3e8)), refs [#93](https://github.com/jolars/fatou/issues/93)

### Dependencies
- updated crates/fatou-parser to v0.7.0

## [0.6.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.5.0...fatou-formatter-v0.6.0) (2026-08-27)

### Features
- **formatter:** verify formatting preserves the program with ast_shape ([`3f4e9c9`](https://github.com/jolars/fatou/commit/3f4e9c93d671071b529089ed9c9cedc81b44f9a1))

### Bug Fixes
- **formatter:** preserve unary numeric calls ([`09320a9`](https://github.com/jolars/fatou/commit/09320a9e1b847ce2863031955f0ccb3f5efd36fc))
- **formatter:** preserve operator call commas ([`cbe6d31`](https://github.com/jolars/fatou/commit/cbe6d31edd16a9411e8741493aaa00e70b0968a7))
- **formatter:** preserve trailing semicolons ([`3e9a47f`](https://github.com/jolars/fatou/commit/3e9a47f5495848d69b597dcd52e448b00e202f78))
- **formatter:** preserve macro argument gaps ([`26297a8`](https://github.com/jolars/fatou/commit/26297a8b4d67fe51270467467dbae54af544129a))
- **formatter:** preserve where brace shapes ([`52d7fbc`](https://github.com/jolars/fatou/commit/52d7fbc3d256fec4e42d3b1da368c87f3460f1a9))
- **formatter:** preserve grouped hex width ([`05b2f72`](https://github.com/jolars/fatou/commit/05b2f7237dd4f0982028928e9798d9b65db11219)), closes [#92](https://github.com/jolars/fatou/issues/92)

### Dependencies
- updated crates/fatou-parser to v0.6.0

## [0.5.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.4.0...fatou-formatter-v0.5.0) (2026-08-26)

### Features
- **formatter:** align trailing comments ([`132272b`](https://github.com/jolars/fatou/commit/132272b3ccfe076a8eb8eff261e021e524d9c9b6))

## [0.4.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.3.3...fatou-formatter-v0.4.0) (2026-08-25)

### Features
- **formatter:** hug bracketed splats ([`d5da2eb`](https://github.com/jolars/fatou/commit/d5da2eb121b09747fb87e336bd9cb63938d19989))

### Dependencies
- updated crates/fatou-parser to v0.5.0

## [0.3.3](https://github.com/jolars/fatou/compare/fatou-formatter-v0.3.2...fatou-formatter-v0.3.3) (2026-08-16)

### Performance Improvements
- **formatter:** stop copying the print stack per fit probe ([`9f317e3`](https://github.com/jolars/fatou/commit/9f317e32e84603fdb8538c7282078d940b93d3f4))

### Dependencies
- updated crates/fatou-parser to v0.4.1

## [0.3.2](https://github.com/jolars/fatou/compare/fatou-formatter-v0.3.1...fatou-formatter-v0.3.2) (2026-08-13)

### Dependencies
- updated crates/fatou-parser to v0.4.0

## [0.3.1](https://github.com/jolars/fatou/compare/fatou-formatter-v0.3.0...fatou-formatter-v0.3.1) (2026-08-09)

### Dependencies
- updated crates/fatou-parser to v0.3.0

## [0.3.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.2.1...fatou-formatter-v0.3.0) (2026-08-07)

### Features
- **parser:** accept `∈` as iteration separator ([`1f5d8d9`](https://github.com/jolars/fatou/commit/1f5d8d90bf9e7dd55d73e1b71a567870145adde7))

### Dependencies
- updated crates/fatou-parser to v0.2.0

## [0.2.1](https://github.com/jolars/fatou/compare/fatou-formatter-v0.2.0...fatou-formatter-v0.2.1) (2026-08-07)

### Bug Fixes
- **deps:** require `fatou-parser` 0.1.1 ([`2f6a764`](https://github.com/jolars/fatou/commit/2f6a764f2d21185f8d73677a82b65500e973a6d3))

## [0.2.0](https://github.com/jolars/fatou/compare/fatou-formatter-v0.1.0...fatou-formatter-v0.2.0) (2026-08-07)

### Features
- **formatter:** add `serde` and `schema` features ([`010f07c`](https://github.com/jolars/fatou/commit/010f07cde08ab22b02932512fecb74188e994182))

# Emela 0.29.3 の構文索引

[検査例の使い方](../README.md)に戻る

各行のリンクは、この種類が実際に現れるコードを開きます。通常の構文は型検査を通った例から選びました。`EOF` と `__LAST` は構文木に出現しないため除外しています。

## 構文ノード（104 種類）

| SyntaxKind | 該当箇所 |
|---|---|
| `ANNOTATION` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `ANNOT_ARG_LIST` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `ANNOT_ARG` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `ANNOT_PATH` | [common/valid/src/lib.emel L4](../common/valid/src/lib.emel#L4) |
| `ARG_LIST` | [common/valid/src/adapter.emel L4](../common/valid/src/adapter.emel#L4) |
| `ASSERT_EXPR` | [common/valid/src/calculation.emel L35](../common/valid/src/calculation.emel#L35) |
| `BINDING` | [common/valid/src/calculation.emel L13](../common/valid/src/calculation.emel#L13) |
| `BIN_EXPR` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `BLOCK_EXPR` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `CALL_EXPR` | [common/valid/src/adapter.emel L4](../common/valid/src/adapter.emel#L4) |
| `CAP_MEMBER` | [common/valid/src/effects.emel L39](../common/valid/src/effects.emel#L39) |
| `CAP_TYPE` | [common/valid/src/effects.emel L29](../common/valid/src/effects.emel#L29) |
| `CONST_DECL` | [common/valid/src/values.emel L1](../common/valid/src/values.emel#L1) |
| `CONST_PAT` | [common/valid/src/values.emel L22](../common/valid/src/values.emel#L22) |
| `DERIVE_CLAUSE` | [common/valid/src/parcel.emel L2](../common/valid/src/parcel.emel#L2) |
| `DIVERT_EXPR` | [common/valid/src/recovery.emel L17](../common/valid/src/recovery.emel#L17) |
| `EFFECT_ALIAS` | [common/valid/src/effects.emel L34](../common/valid/src/effects.emel#L34) |
| `EFFECT_DECL` | [common/valid/src/effects.emel L1](../common/valid/src/effects.emel#L1) |
| `EFFECT_LABEL` | [common/valid/src/effects.emel L5](../common/valid/src/effects.emel#L5) |
| `EFFECT_SET` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `ENUM_DECL` | [common/valid/src/values.emel L4](../common/valid/src/values.emel#L4) |
| `ERROR_DECL` | [common/valid/src/recovery.emel L1](../common/valid/src/recovery.emel#L1) |
| `ERROR_SET` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `ESCAPE_EXPR` | [common/valid/src/recovery.emel L11](../common/valid/src/recovery.emel#L11) |
| `FAILS_CLAUSE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `FAIL_EXPR` | [common/valid/src/recovery.emel L5](../common/valid/src/recovery.emel#L5) |
| `FIELD_EXPR` | [common/valid/src/effects.emel L10](../common/valid/src/effects.emel#L10) |
| `FIELD_LIST` | [common/valid/src/effects.emel L7](../common/valid/src/effects.emel#L7) |
| `FIELD_PAT` | [common/valid/src/recovery.emel L33](../common/valid/src/recovery.emel#L33) |
| `FIELD` | [common/valid/src/effects.emel L7](../common/valid/src/effects.emel#L7) |
| `FN_DECL` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `FN_TYPE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `HANDLER_DECL` | [common/valid/src/effects.emel L7](../common/valid/src/effects.emel#L7) |
| `HANDLER_EFFECT` | [common/valid/src/effects.emel L7](../common/valid/src/effects.emel#L7) |
| `HANDLER_INIT` | [common/valid/src/effects.emel L8](../common/valid/src/effects.emel#L8) |
| `HANDLER_RELEASE` | [common/valid/src/effects.emel L9](../common/valid/src/effects.emel#L9) |
| `IDENT_PAT` | [common/valid/src/values.emel L16](../common/valid/src/values.emel#L16) |
| `IF_EXPR` | [common/valid/src/calculation.emel L11](../common/valid/src/calculation.emel#L11) |
| `IMPL_DECL` | [common/valid/src/parcel.emel L19](../common/valid/src/parcel.emel#L19) |
| `IMPL_TYPE` | [common/valid/src/parcel.emel L19](../common/valid/src/parcel.emel#L19) |
| `IMPORT_LIST` | [common/valid/src/lib.emel L2](../common/valid/src/lib.emel#L2) |
| `IMPORT` | [common/valid/src/lib.emel L1](../common/valid/src/lib.emel#L1) |
| `INTERP` | [common/valid/src/parcel.emel L9](../common/valid/src/parcel.emel#L9) |
| `ITEM_LIST` | [common/valid/src/effects.emel L1](../common/valid/src/effects.emel#L1) |
| `LAMBDA_EXPR` | [common/valid/src/calculation.emel L16](../common/valid/src/calculation.emel#L16) |
| `LAYER_DECL` | [common/valid/src/effects.emel L24](../common/valid/src/effects.emel#L24) |
| `LIST_EXPR` | [common/valid/src/values.emel L37](../common/valid/src/values.emel#L37) |
| `LIST_PAT` | [common/valid/src/values.emel L30](../common/valid/src/values.emel#L30) |
| `LITERAL_PAT` | [common/valid/src/values.emel L14](../common/valid/src/values.emel#L14) |
| `LITERAL` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `LOCAL_FN` | [common/valid/src/calculation.emel L10](../common/valid/src/calculation.emel#L10) |
| `LOOP_EXPR` | [common/valid/src/calculation.emel L24](../common/valid/src/calculation.emel#L24) |
| `LOOP_PARAM_LIST` | [common/valid/src/calculation.emel L24](../common/valid/src/calculation.emel#L24) |
| `LOOP_PARAM` | [common/valid/src/calculation.emel L24](../common/valid/src/calculation.emel#L24) |
| `MATCH_ARM_LIST` | [common/valid/src/recovery.emel L11](../common/valid/src/recovery.emel#L11) |
| `MATCH_ARM` | [common/valid/src/recovery.emel L12](../common/valid/src/recovery.emel#L12) |
| `MATCH_EXPR` | [common/valid/src/values.emel L11](../common/valid/src/values.emel#L11) |
| `MATCH_GUARD` | [common/valid/src/values.emel L13](../common/valid/src/values.emel#L13) |
| `MEMBER_SIG` | [common/valid/src/effects.emel L14](../common/valid/src/effects.emel#L14) |
| `NAMED_ARG` | [common/valid/src/calculation.emel L38](../common/valid/src/calculation.emel#L38) |
| `NAME_REF` | [common/valid/src/adapter.emel L4](../common/valid/src/adapter.emel#L4) |
| `OP_SIG` | [common/valid/src/effects.emel L2](../common/valid/src/effects.emel#L2) |
| `PARAM_LIST` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `PARAM_TYPE_LIST` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `PARAM` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `PAREN_EXPR` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `PAREN_TYPE` | [common/valid/src/calculation.emel L5](../common/valid/src/calculation.emel#L5) |
| `PATH_EXPR` | [common/valid/src/parcel.emel L5](../common/valid/src/parcel.emel#L5) |
| `PATH_TYPE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `PATH` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `PAT_ARG_LIST` | [common/valid/src/recovery.emel L12](../common/valid/src/recovery.emel#L12) |
| `PREFIX_EXPR` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `REJOIN_EXPR` | [common/valid/src/recovery.emel L21](../common/valid/src/recovery.emel#L21) |
| `REST_EXPR` | [common/valid/src/values.emel L37](../common/valid/src/values.emel#L37) |
| `REST_PAT` | [common/valid/src/values.emel L14](../common/valid/src/values.emel#L14) |
| `RET_TYPE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `ROOT` | [common/valid/src/adapter.emel L1](../common/valid/src/adapter.emel#L1) |
| `SELF_TYPE` | [common/valid/src/parcel.emel L14](../common/valid/src/parcel.emel#L14) |
| `SPREAD_ARG` | [common/valid/src/parcel.emel L28](../common/valid/src/parcel.emel#L28) |
| `STRING` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `SUPPLY` | [common/valid/src/effects.emel L25](../common/valid/src/effects.emel#L25) |
| `TRAIT_DECL` | [common/valid/src/parcel.emel L12](../common/valid/src/parcel.emel#L12) |
| `TUPLE_EXPR` | [common/valid/src/values.emel L37](../common/valid/src/values.emel#L37) |
| `TUPLE_FIELD_LIST` | [common/valid/src/values.emel L7](../common/valid/src/values.emel#L7) |
| `TUPLE_PAT` | [common/valid/src/values.emel L30](../common/valid/src/values.emel#L30) |
| `TUPLE_TYPE` | [common/valid/src/values.emel L28](../common/valid/src/values.emel#L28) |
| `TYPE_ARG_LIST` | [common/valid/src/recovery.emel L16](../common/valid/src/recovery.emel#L16) |
| `TYPE_DECL` | [common/valid/src/parcel.emel L1](../common/valid/src/parcel.emel#L1) |
| `TYPE_PARAM_LIST` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `TYPE_PARAM` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `TYPE_VAR` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `UNDERSCORE_EXPR` | [common/valid/src/values.emel L67](../common/valid/src/values.emel#L67) |
| `UNIT_EXPR` | [common/valid/src/effects.emel L9](../common/valid/src/effects.emel#L9) |
| `UNIT_PAT` | [common/valid/src/values.emel L42](../common/valid/src/values.emel#L42) |
| `UNIT_TYPE` | [common/valid/src/values.emel L40](../common/valid/src/values.emel#L40) |
| `USES_CLAUSE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `USE_EXPR` | [common/legacy.emel L12](../common/legacy.emel#L12) |
| `VARIANT_LIST` | [common/valid/src/values.emel L4](../common/valid/src/values.emel#L4) |
| `VARIANT_PAT` | [common/valid/src/recovery.emel L12](../common/valid/src/recovery.emel#L12) |
| `VARIANT` | [common/valid/src/values.emel L5](../common/valid/src/values.emel#L5) |
| `WILDCARD_PAT` | [common/valid/src/recovery.emel L12](../common/valid/src/recovery.emel#L12) |
| `WITH_BIND` | [common/valid/src/effects.emel L39](../common/valid/src/effects.emel#L39) |
| `WITH_BY` | [common/valid/src/effects.emel L51](../common/valid/src/effects.emel#L51) |
| `WITH_EXPR` | [common/valid/src/effects.emel L39](../common/valid/src/effects.emel#L39) |

## トークン（73 種類）

| SyntaxKind | 該当箇所 |
|---|---|
| `AMP2` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `ASSERT_KW` | [common/valid/src/calculation.emel L35](../common/valid/src/calculation.emel#L35) |
| `AT` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `BANG` | [common/valid/src/calculation.emel L37](../common/valid/src/calculation.emel#L37) |
| `COLON` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `COMMA` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `COMMENT` | [common/valid/src/adapter.emel L1](../common/valid/src/adapter.emel#L1) |
| `CONST_KW` | [common/valid/src/values.emel L1](../common/valid/src/values.emel#L1) |
| `DOC_COMMENT` | [common/valid/src/parcel.emel L1](../common/valid/src/parcel.emel#L1) |
| `DOT2` | [common/valid/src/parcel.emel L28](../common/valid/src/parcel.emel#L28) |
| `DOT` | [common/valid/src/effects.emel L10](../common/valid/src/effects.emel#L10) |
| `EFFECT_KW` | [common/valid/src/effects.emel L1](../common/valid/src/effects.emel#L1) |
| `ELSE_KW` | [common/valid/src/calculation.emel L11](../common/valid/src/calculation.emel#L11) |
| `ENUM_KW` | [common/valid/src/values.emel L4](../common/valid/src/values.emel#L4) |
| `EQ2` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `EQ` | [common/valid/src/calculation.emel L13](../common/valid/src/calculation.emel#L13) |
| `ERROR_KW` | [common/valid/src/recovery.emel L1](../common/valid/src/recovery.emel#L1) |
| `ESCAPE_KW` | [common/valid/src/recovery.emel L11](../common/valid/src/recovery.emel#L11) |
| `FAIL_KW` | [common/valid/src/recovery.emel L5](../common/valid/src/recovery.emel#L5) |
| `FLOAT` | [common/valid/src/calculation.emel L30](../common/valid/src/calculation.emel#L30) |
| `FN_KW` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `GTEQ` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `GT` | [common/valid/src/calculation.emel L11](../common/valid/src/calculation.emel#L11) |
| `HANDLER_KW` | [common/valid/src/effects.emel L7](../common/valid/src/effects.emel#L7) |
| `IF_KW` | [common/valid/src/calculation.emel L11](../common/valid/src/calculation.emel#L11) |
| `IMPL_KW` | [common/valid/src/parcel.emel L19](../common/valid/src/parcel.emel#L19) |
| `IMPORT_KW` | [common/valid/src/lib.emel L1](../common/valid/src/lib.emel#L1) |
| `INTERP_END` | [common/valid/src/parcel.emel L9](../common/valid/src/parcel.emel#L9) |
| `INTERP_START` | [common/valid/src/parcel.emel L9](../common/valid/src/parcel.emel#L9) |
| `INT` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `LAYER_KW` | [common/valid/src/effects.emel L24](../common/valid/src/effects.emel#L24) |
| `LEFT_ARROW` | [common/valid/src/effects.emel L34](../common/valid/src/effects.emel#L34) |
| `LOOP_KW` | [common/valid/src/calculation.emel L24](../common/valid/src/calculation.emel#L24) |
| `LOWER_NAME` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `LTEQ` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `LT` | [common/valid/src/calculation.emel L11](../common/valid/src/calculation.emel#L11) |
| `L_BRACE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `L_BRACK` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `L_PAREN` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `MATCH_KW` | [common/valid/src/values.emel L11](../common/valid/src/values.emel#L11) |
| `MINUS` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `NEQ` | [common/valid/src/values.emel L60](../common/valid/src/values.emel#L60) |
| `NEWLINE_CONT` | [common/valid/src/calculation.emel L14](../common/valid/src/calculation.emel#L14) |
| `NEWLINE` | [common/valid/src/adapter.emel L1](../common/valid/src/adapter.emel#L1) |
| `OPAQUE_KW` | [common/valid/src/parcel.emel L2](../common/valid/src/parcel.emel#L2) |
| `PERCENT` | [common/valid/src/calculation.emel L16](../common/valid/src/calculation.emel#L16) |
| `PIPE2` | [common/valid/src/calculation.emel L2](../common/valid/src/calculation.emel#L2) |
| `PIPE_GT` | [common/valid/src/calculation.emel L15](../common/valid/src/calculation.emel#L15) |
| `PIPE` | [common/valid/src/calculation.emel L16](../common/valid/src/calculation.emel#L16) |
| `PLUS` | [common/valid/src/calculation.emel L13](../common/valid/src/calculation.emel#L13) |
| `PUB_KW` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `QUESTION` | [common/valid/src/recovery.emel L21](../common/valid/src/recovery.emel#L21) |
| `R_BRACE` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `R_BRACK` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `R_PAREN` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `SELF_KW` | [common/valid/src/effects.emel L10](../common/valid/src/effects.emel#L10) |
| `SELF_TYPE_KW` | [common/valid/src/effects.emel L8](../common/valid/src/effects.emel#L8) |
| `SLASH` | [common/valid/src/calculation.emel L13](../common/valid/src/calculation.emel#L13) |
| `STAR` | [common/valid/src/calculation.emel L13](../common/valid/src/calculation.emel#L13) |
| `STRING_QUOTE` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `STRING_TEXT` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `SUSPEND_KW` | [v029/valid/src/lib.emel L5](../v029/valid/src/lib.emel#L5) |
| `THIN_ARROW` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `TRAIT_KW` | [common/valid/src/parcel.emel L12](../common/valid/src/parcel.emel#L12) |
| `TRIPLE_QUOTE` | [common/valid/src/values.emel L48](../common/valid/src/values.emel#L48) |
| `TYPE_KW` | [common/valid/src/parcel.emel L2](../common/valid/src/parcel.emel#L2) |
| `TYPE_NAME` | [common/valid/src/adapter.emel L3](../common/valid/src/adapter.emel#L3) |
| `UNDERSCORE` | [common/valid/src/recovery.emel L12](../common/valid/src/recovery.emel#L12) |
| `UPPER_NAME` | [common/valid/src/parcel.emel L23](../common/valid/src/parcel.emel#L23) |
| `USE_KW` | [common/valid/src/effects.emel L29](../common/valid/src/effects.emel#L29) |
| `WHERE_KW` | [common/valid/src/values.emel L13](../common/valid/src/values.emel#L13) |
| `WHITESPACE` | [common/valid/src/adapter.emel L2](../common/valid/src/adapter.emel#L2) |
| `WITH_KW` | [common/valid/src/effects.emel L39](../common/valid/src/effects.emel#L39) |

## 不正入力と構文回復（4 種類）

| SyntaxKind | 該当箇所 |
|---|---|
| `AS_KW` | [common/invalid/reserved_alias.emel L2](../common/invalid/reserved_alias.emel#L2) |
| `ERROR_TOKEN` | [common/invalid/bad_token.emel L2](../common/invalid/bad_token.emel#L2) |
| `ERROR` | [common/invalid/bad_token.emel L2](../common/invalid/bad_token.emel#L2) |
| `RESERVED_KW` | [common/invalid/reserved_name.emel L2](../common/invalid/reserved_name.emel#L2) |

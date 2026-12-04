# Battle.net Agent fixtures

`product.db` is a minimal, hand-built Agent product database (protobuf) with clearly fake synthetic install paths under `Z:/pb_fx/...` (not a real host layout). Hashes and account-adjacent strings from a live host DB are not included.

Used by `tests/providers_battlenet.rs` and unit tests in `providers::battlenet::product_db`.

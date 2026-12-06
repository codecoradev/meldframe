/// Version of the stored file and snapshot shape. Every stored file and snapshot carries it (column
/// `schema_version`, see `migrations/0001_init.sql`). Bump it when a change to [`crate::Node`] or
/// [`crate::Command`] needs a migration of stored data; purely additive optional fields do not, and neither does a new
/// value of a closed enum that no stored file holds yet (`LayoutMode::Grid`, E3.6: the model refuses it until the
/// export can write it). An older build refuses a file that uses such a field or value, so the web, wasm and server
/// builds ship together.
pub const SCHEMA_VERSION: u32 = 1;

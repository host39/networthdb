mod grant;

pub(crate) use crate::operations::readonly::grant::valid_identifier;
pub use crate::operations::readonly::grant::{GrantError, grant};

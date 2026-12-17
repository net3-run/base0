// DON'T EDIT , GEN BY base0_gen

use base0_sql::site0;
use base0_trait::site0_raw::{Site0Raw};
use hipg::Conn;

use crate::{Base0, Error, error::PgResExt};

impl<C: Conn> Site0Raw for Base0<C> {
  type Err = Error;

}

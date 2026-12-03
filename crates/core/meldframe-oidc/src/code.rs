//! The one way a refusal of this crate is written as text: its stable code, and nothing the input said.

/// `Display` (the code) and `std::error::Error` for each error type named, all of which have `code(&self)`.
macro_rules! text_of_code {
    ($($error:ty),+ $(,)?) => {$(
        impl ::std::fmt::Display for $error {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.code())
            }
        }

        impl ::std::error::Error for $error {}
    )+};
}

pub(crate) use text_of_code;

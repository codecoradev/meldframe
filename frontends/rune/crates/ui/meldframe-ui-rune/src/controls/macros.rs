//! The macros the builders of the controls share, so that no method is written twice.

/// `Debug` for a builder that holds closures: its name and its key.
macro_rules! debug_builder {
    ($($ty:ident),*) => {$(
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($ty)).field("key", &self.key).finish_non_exhaustive()
            }
        }
    )*};
}

/// `disabled` of a builder that has a `state` field.
macro_rules! disabled {
    () => {
        pub fn disabled(self, d: bool) -> Self {
            if d { self.state(State::Disabled) } else { self }
        }
    };
}

/// `on_press` and `on_press_tx` of a builder that forwards them to the kit's own, in its `inner` field.
macro_rules! presses {
    () => {
        pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
            self.inner = self.inner.on_press(f);
            self
        }
        pub fn on_press_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
            self.inner = self.inner.on_press_tx(f);
            self
        }
    };
}

/// `description` of a builder with a `description` field: the text, which is left out when it is blank.
macro_rules! description {
    () => {
        pub fn description(mut self, d: impl Into<String>) -> Self {
            self.description = Some(d.into()).filter(|d| !d.trim().is_empty());
            self
        }
    };
}

/// `on_select` of a builder with a `pick` field: called with the id of the item a click, a key or a move of the focus by key asks for,
/// once for each.
macro_rules! picks {
    () => {
        pub fn on_select<S: 'static>(mut self, f: impl Fn(&mut S, &str) + 'static) -> Self {
            self.pick = Some(super::support::picker(f));
            self
        }
    };
}

/// `placeholder` of a builder with a `placeholder` field: the text shown while the field is empty.
macro_rules! placeholder {
    () => {
        /// Shown while the field is empty, such as `Mixed` for a value the parts of a whole do not share.
        pub fn placeholder(mut self, p: impl Into<String>) -> Self {
            self.placeholder = p.into();
            self
        }
    };
}

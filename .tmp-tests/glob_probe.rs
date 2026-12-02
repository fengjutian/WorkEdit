// Probe: does `use super::*;` in a child module bring in a *private* `use`
// of an external item declared in the parent module? The platform crate's
// test modules rely on this to see `Palette`.
pub mod ext {
    pub struct Thing;

    impl Thing {
        pub fn new() -> Thing {
            Thing
        }
    }
}

mod parent {
    // A private `use` of an item from another module, like
    // `use crate::theme::Palette;`.
    use crate::ext::Thing;

    pub fn helper() -> Thing {
        Thing::new()
    }

    mod tests {
        use super::*;

        #[test]
        fn the_import_of_the_parent_is_in_scope() {
            let _thing = Thing::new();
            let _same = super::helper();
        }
    }
}

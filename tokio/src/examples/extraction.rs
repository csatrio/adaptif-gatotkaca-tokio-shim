//! Method extraction: keep tokio's struct name and public methods, and delegate each extracted method to an
//! implementor-provided trait object.
//!
//! The performant handle is `&'static dyn Trait`: a trait-object reference is `Copy`, so the struct allocates
//! nothing, clones nothing and drops nothing. The implementor keeps one implementation per runtime (a `static`, or
//! a value leaked once by the runtime) and every struct stores only the two-word fat pointer. A virtual call stays;
//! when the implementation cannot be `'static` (several runtimes with teardown, or per-instance state), store
//! `Arc<dyn Trait>` created once per runtime and clone it per struct: still one heap allocation per runtime, not one
//! `Box` per struct.

// The trait the implementor fills in. `Send + Sync` is required because tokio's types cross threads.
trait ExtractMethod: Send + Sync {
    fn my_method(&self) -> String;
}

// The struct keeps tokio's name and does not expose which implementation it uses.
struct MyStruct {
    implementation: &'static dyn ExtractMethod,
}

impl MyStruct {
    // `construct` is the extraction constructor; upstream's `new` keeps its own name.
    fn construct(implementation: &'static dyn ExtractMethod) -> Self {
        Self { implementation }
    }
}

// Generate the delegating inherent methods from the extracted trait's signatures. The Python extractor emits each
// signature here (or emits the methods directly when a signature needs generics, async or lifetimes).
macro_rules! impl_extract_method {
    ($vis:vis $struct_name:ident, $trait_name:ident, {
        $(
            $(#[$meta:meta])*
            fn $method:ident(&self $(, $arg:ident: $arg_ty:ty)*) -> $return:ty;
        )*
    }) => {
        impl $struct_name {
            $(
                $(#[$meta])*
                #[inline]
                $vis fn $method(&self $(, $arg: $arg_ty)*) -> $return {
                    let implementation: &dyn $trait_name = &*self.implementation;
                    implementation.$method($($arg),*)
                }
            )*
        }
    };
}

impl_extract_method!(MyStruct, ExtractMethod, {
    fn my_method(&self) -> String;
});

#[cfg(test)]
mod tests {
    use super::*;

    struct CustomLibrary;

    impl ExtractMethod for CustomLibrary {
        fn my_method(&self) -> String {
            "custom library".to_owned()
        }
    }

    static CUSTOM: CustomLibrary = CustomLibrary;

    #[test]
    fn delegates_to_the_implementor() {
        let value = MyStruct::construct(&CUSTOM);
        assert_eq!(value.my_method(), "custom library");
    }

    #[test]
    fn holds_only_the_trait_object_pointer() {
        assert_eq!(std::mem::size_of::<MyStruct>(), std::mem::size_of::<&'static dyn ExtractMethod>());
    }
}

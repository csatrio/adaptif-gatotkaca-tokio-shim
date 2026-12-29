// trait object can be copied directly

// for struct object, you extract the method trait from the struct, and then call the method on the trait object. This allows you to extract the method from the struct without needing to know the concrete type of the struct at compile time.

// extract the traits
trait ExtractMethod {
    fn my_method(&self) -> String;
}

// name the struct like how tokio name it
struct MyStruct {
    implementation: Box<dyn ExtractMethod>,
}

// we always do this construction for the struct, so we can implement a constructor for it
// we didn't use new so that the new method still look like the original struct's new method
impl MyStruct {
    fn construct(implementation: Box<dyn ExtractMethod>) -> Self {
        MyStruct { implementation }
    }
}

// then write a macro to implement the extracted method for the struct
macro_rules! impl_extract_method {
    ($struct_name:ident, $trait_name:ident) => {
        impl $struct_name {
            fn my_method(&self) -> String {
                self.implementation.my_method()
            }
        }
    };
}


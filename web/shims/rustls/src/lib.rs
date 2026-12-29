//! The browser does the encryption: nothing to set up.
pub mod crypto {
    pub struct CryptoProvider;
    impl CryptoProvider {
        pub fn get_default() -> Option<&'static CryptoProvider> {
            Some(&CryptoProvider)
        }
        pub fn install_default(self) -> Result<(), CryptoProvider> {
            Ok(())
        }
    }
    pub mod ring {
        pub fn default_provider() -> super::CryptoProvider {
            super::CryptoProvider
        }
    }
}

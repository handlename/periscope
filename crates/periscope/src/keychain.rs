use keyring::{Entry, Error};

const SERVICE: &str = "periscope";
const ACCOUNT: &str = "github-pat";

/// The GitHub PAT in the macOS Keychain. Not covered by automated tests; checked by hand
/// with `security find-generic-password -s periscope`.
pub fn get_pat() -> Result<Option<String>, Error> {
    match Entry::new(SERVICE, ACCOUNT)?.get_password() {
        Ok(pat) => Ok(Some(pat)),
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn set_pat(pat: &str) -> Result<(), Error> {
    Entry::new(SERVICE, ACCOUNT)?.set_password(pat)
}

pub fn delete_pat() -> Result<(), Error> {
    match Entry::new(SERVICE, ACCOUNT)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(e),
    }
}

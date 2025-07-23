//! Dialog MLS constants

use openmls::extensions::ExtensionType;
use openmls_traits::types::Ciphersuite;

/// Nostr Group Data extension type
pub const NOSTR_GROUP_DATA_EXTENSION_TYPE: u16 = 0xF2EE; // Be FREE

/// Default ciphersuite for Nostr Groups.
/// This is also the only required ciphersuite for Nostr Groups.
pub const DEFAULT_CIPHERSUITE: Ciphersuite =
    Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// Required extensions for Nostr Groups.
pub const REQUIRED_EXTENSIONS: [ExtensionType; 4] = [
    ExtensionType::RequiredCapabilities,
    ExtensionType::LastResort,
    ExtensionType::RatchetTree,
    ExtensionType::Unknown(NOSTR_GROUP_DATA_EXTENSION_TYPE),
];

/// Dialog MLS storage version - used for OpenMLS StorageProvider compatibility
pub const DIALOG_STORAGE_VERSION: u16 = 1;
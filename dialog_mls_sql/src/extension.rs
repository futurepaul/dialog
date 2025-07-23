// Copyright (c) 2024-2025 Jeff Gardner
// Copyright (c) 2025 Rust Nostr Developers
// Distributed under the MIT software license

//! Nostr Group Extension functionality for MLS Group Context.
//! This is a required extension for Nostr Groups as per NIP-104.

use std::collections::BTreeSet;
use std::str;

use nostr::secp256k1::rand::rngs::OsRng;
use nostr::secp256k1::rand::Rng;
use nostr::util::hex;
use nostr::{PublicKey, RelayUrl};
use openmls::extensions::{Extension, ExtensionType};
use openmls::group::{GroupContext, MlsGroup};
use tls_codec::{
    DeserializeBytes, TlsDeserialize, TlsDeserializeBytes, TlsSerialize, TlsSerializeBytes, TlsSize,
};

use crate::constants::NOSTR_GROUP_DATA_EXTENSION_TYPE;
use crate::error::Error;

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    TlsSerialize,
    TlsDeserialize,
    TlsDeserializeBytes,
    TlsSerializeBytes,
    TlsSize,
)]
pub(crate) struct RawNostrGroupDataExtension {
    pub nostr_group_id: [u8; 32],
    pub name: Vec<u8>,
    pub description: Vec<u8>,
    pub admin_pubkeys: Vec<Vec<u8>>,
    pub relays: Vec<Vec<u8>>,
    pub image_url: Vec<u8>,
    pub image_key: Vec<u8>,
}

/// This is an MLS Group Context extension used to store the group's name,
/// description, ID, admin identities, image URL, and image encryption key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NostrGroupDataExtension {
    /// Nostr Group ID
    pub nostr_group_id: [u8; 32],
    /// Group name
    pub name: String,
    /// Group description
    pub description: String,
    /// Group admins
    pub admins: BTreeSet<PublicKey>,
    /// Relays
    pub relays: BTreeSet<RelayUrl>,
    /// Group image URL (optional)
    pub image_url: Option<String>,
    /// Private key to decrypt group image (encrypted when stored)
    pub image_key: Option<Vec<u8>>,
}

impl NostrGroupDataExtension {
    /// Nostr Group Data extension type
    pub const EXTENSION_TYPE: u16 = NOSTR_GROUP_DATA_EXTENSION_TYPE;

    /// Creates a new NostrGroupDataExtension with the given parameters.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the group
    /// * `description` - A description of the group's purpose
    /// * `admin_identities` - A list of Nostr public keys that have admin privileges
    /// * `relays` - A list of relay URLs where group messages will be published
    ///
    /// # Returns
    ///
    /// A new NostrGroupDataExtension instance with a randomly generated group ID and
    /// the provided parameters converted to bytes. This group ID value is what's used when publishing
    /// events to Nostr relays for the group.
    pub fn new<T1, T2, T3, IA, IR>(
        name: T1,
        description: T2,
        admins: IA,
        relays: IR,
        image_url: Option<T3>,
        image_key: Option<Vec<u8>>,
    ) -> Self
    where
        T1: Into<String>,
        T2: Into<String>,
        T3: Into<String>,
        IA: IntoIterator<Item = PublicKey>,
        IR: IntoIterator<Item = RelayUrl>,
    {
        // Generate a random 32-byte group ID
        let mut rng = OsRng;
        let random_bytes: [u8; 32] = rng.gen();

        Self {
            nostr_group_id: random_bytes,
            name: name.into(),
            description: description.into(),
            admins: admins.into_iter().collect(),
            relays: relays.into_iter().collect(),
            image_url: image_url.map(Into::into),
            image_key,
        }
    }

    fn from_raw(raw: RawNostrGroupDataExtension) -> Result<Self, Error> {
        let mut admins = BTreeSet::new();
        for admin in raw.admin_pubkeys {
            let bytes = hex::decode(&admin)?;
            let pk = PublicKey::from_slice(&bytes)?;
            admins.insert(pk);
        }

        let mut relays = BTreeSet::new();
        for relay in raw.relays {
            let url: &str = str::from_utf8(&relay)?;
            let url = RelayUrl::parse(url)?;
            relays.insert(url);
        }

        let image_url = if raw.image_url.is_empty() {
            None
        } else {
            Some(String::from_utf8(raw.image_url)?)
        };

        let image_key = if raw.image_key.is_empty() {
            None
        } else {
            Some(raw.image_key)
        };

        Ok(Self {
            nostr_group_id: raw.nostr_group_id,
            name: String::from_utf8(raw.name)?,
            description: String::from_utf8(raw.description)?,
            admins,
            relays,
            image_url,
            image_key,
        })
    }

    /// Attempts to extract and deserialize a NostrGroupDataExtension from a GroupContext.
    ///
    /// # Arguments
    ///
    /// * `group_context` - Reference to the GroupContext containing the extension
    ///
    /// # Returns
    ///
    /// * `Ok(NostrGroupDataExtension)` - Successfully extracted and deserialized extension
    /// * `Err(Error)` - Failed to find or deserialize the extension
    pub fn from_group_context(group_context: &GroupContext) -> Result<Self, Error> {
        let group_data_extension = match group_context.extensions().iter().find(|ext| {
            ext.extension_type() == ExtensionType::Unknown(NOSTR_GROUP_DATA_EXTENSION_TYPE)
        }) {
            Some(Extension::Unknown(_, ext)) => ext,
            Some(_) => return Err(Error::UnexpectedExtensionType),
            None => return Err(Error::NostrGroupDataExtensionNotFound),
        };

        let (deserialized, _) =
            RawNostrGroupDataExtension::tls_deserialize_bytes(&group_data_extension.0)?;

        Self::from_raw(deserialized)
    }

    /// Attempts to extract and deserialize a NostrGroupDataExtension from an MlsGroup.
    ///
    /// # Arguments
    ///
    /// * `group` - Reference to the MlsGroup containing the extension
    pub fn from_group(group: &MlsGroup) -> Result<Self, Error> {
        let group_data_extension = match group.extensions().iter().find(|ext| {
            ext.extension_type() == ExtensionType::Unknown(NOSTR_GROUP_DATA_EXTENSION_TYPE)
        }) {
            Some(Extension::Unknown(_, ext)) => ext,
            Some(_) => return Err(Error::UnexpectedExtensionType),
            None => return Err(Error::NostrGroupDataExtensionNotFound),
        };

        let (deserialized, _) =
            RawNostrGroupDataExtension::tls_deserialize_bytes(&group_data_extension.0)?;

        Self::from_raw(deserialized)
    }

    /// Returns the group ID as a hex-encoded string.
    pub fn nostr_group_id(&self) -> String {
        hex::encode(self.nostr_group_id)
    }

    /// Get nostr group data extension type
    #[inline]
    pub fn extension_type(&self) -> u16 {
        Self::EXTENSION_TYPE
    }

    /// Sets the group ID using a 32-byte array.
    ///
    /// # Arguments
    ///
    /// * `nostr_group_id` - The new 32-byte group ID
    pub fn set_nostr_group_id(&mut self, nostr_group_id: [u8; 32]) {
        self.nostr_group_id = nostr_group_id;
    }

    /// Returns the group name as a UTF-8 string.
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// Sets the group name.
    ///
    /// # Arguments
    ///
    /// * `name` - The new group name
    pub fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// Returns the group description as a UTF-8 string.
    pub fn description(&self) -> &str {
        self.description.as_str()
    }

    /// Sets the group description.
    ///
    /// # Arguments
    ///
    /// * `description` - The new group description
    pub fn set_description(&mut self, description: String) {
        self.description = description;
    }

    /// Adds a new admin identity to the list.
    pub fn add_admin(&mut self, public_key: PublicKey) {
        self.admins.insert(public_key);
    }

    /// Removes an admin identity from the list if it exists.
    pub fn remove_admin(&mut self, public_key: &PublicKey) {
        self.admins.remove(public_key);
    }

    /// Adds a new relay URL to the list.
    pub fn add_relay(&mut self, relay: RelayUrl) {
        self.relays.insert(relay);
    }

    /// Removes a relay URL from the list if it exists.
    pub fn remove_relay(&mut self, relay: &RelayUrl) {
        self.relays.remove(relay);
    }

    /// Returns the group image URL.
    pub fn image_url(&self) -> Option<&str> {
        self.image_url.as_deref()
    }

    /// Sets the group image URL.
    ///
    /// # Arguments
    ///
    /// * `image` - The new image URL (optional)
    pub fn set_image_url(&mut self, image_url: Option<String>) {
        self.image_url = image_url;
    }

    /// Returns the group image key.
    pub fn image_key(&self) -> Option<&Vec<u8>> {
        self.image_key.as_ref()
    }

    /// Sets the group image key.
    ///
    /// # Arguments
    ///
    /// * `image_key` - The new image encryption key (optional)
    pub fn set_image_key(&mut self, image_key: Option<Vec<u8>>) {
        self.image_key = image_key;
    }

    pub(crate) fn as_raw(&self) -> RawNostrGroupDataExtension {
        RawNostrGroupDataExtension {
            nostr_group_id: self.nostr_group_id,
            name: self.name.as_bytes().to_vec(),
            description: self.description.as_bytes().to_vec(),
            admin_pubkeys: self
                .admins
                .iter()
                .map(|pk| pk.to_hex().into_bytes())
                .collect(),
            relays: self
                .relays
                .iter()
                .map(|url| url.to_string().into_bytes())
                .collect(),
            image_url: self
                .image_url
                .as_ref()
                .map_or_else(Vec::new, |img| img.as_bytes().to_vec()),
            image_key: self.image_key.clone().unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostr::Keys;

    fn create_test_extension() -> NostrGroupDataExtension {
        let admin_keys = Keys::generate();
        let relay_url = RelayUrl::parse("wss://relay.example.com").unwrap();
        
        NostrGroupDataExtension::new(
            "Test Group",
            "A test group for extension testing",
            vec![admin_keys.public_key()],
            vec![relay_url],
            Some("https://example.com/image.png"),
            Some(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
        )
    }

    #[test]
    fn test_extension_creation() {
        let ext = create_test_extension();
        
        assert_eq!(ext.name(), "Test Group");
        assert_eq!(ext.description(), "A test group for extension testing");
        assert_eq!(ext.admins.len(), 1);
        assert_eq!(ext.relays.len(), 1);
        assert!(ext.image_url().is_some());
        assert!(ext.image_key().is_some());
    }

    #[test]
    fn test_extension_with_minimal_data() {
        let ext = NostrGroupDataExtension::new(
            "Minimal Group",
            "Minimal description",
            vec![],
            vec![],
            None::<String>,
            None::<Vec<u8>>,
        );
        
        assert_eq!(ext.name(), "Minimal Group");
        assert_eq!(ext.description(), "Minimal description");
        assert_eq!(ext.admins.len(), 0);
        assert_eq!(ext.relays.len(), 0);
        assert!(ext.image_url().is_none());
        assert!(ext.image_key().is_none());
    }

    #[test]
    fn test_extension_with_multiple_admins_and_relays() {
        let admin1 = Keys::generate().public_key();
        let admin2 = Keys::generate().public_key();
        let admin3 = Keys::generate().public_key();
        
        let relay1 = RelayUrl::parse("wss://relay1.example.com").unwrap();
        let relay2 = RelayUrl::parse("wss://relay2.example.com").unwrap();
        let relay3 = RelayUrl::parse("wss://relay3.example.com").unwrap();
        
        let ext = NostrGroupDataExtension::new(
            "Multi-Admin Group",
            "Group with multiple admins and relays",
            vec![admin1, admin2, admin3],
            vec![relay1, relay2, relay3],
            Some("https://example.com/group.jpg"),
            Some(vec![0xff; 32]), // 32-byte key
        );
        
        assert_eq!(ext.name(), "Multi-Admin Group");
        assert_eq!(ext.admins.len(), 3);
        assert_eq!(ext.relays.len(), 3);
        assert!(ext.admins.contains(&admin1));
        assert!(ext.admins.contains(&admin2));
        assert!(ext.admins.contains(&admin3));
        assert_eq!(ext.image_key().as_ref().unwrap().len(), 32);
    }

    #[test]
    fn test_extension_serialization_roundtrip() {
        let original = create_test_extension();
        
        // Convert to raw extension
        let raw = original.as_raw();
        
        // Verify raw extension has the expected structure
        assert_eq!(raw.name, b"Test Group");
        assert_eq!(raw.description, b"A test group for extension testing");
        assert_eq!(raw.admin_pubkeys.len(), 1);
        assert_eq!(raw.relays.len(), 1);
        assert_eq!(raw.image_url, b"https://example.com/image.png");
        assert_eq!(raw.image_key.len(), 16);
        
        // Convert back from raw
        let restored = NostrGroupDataExtension::from_raw(raw).unwrap();
        
        // Verify all fields match
        assert_eq!(restored.name(), original.name());
        assert_eq!(restored.description(), original.description());
        assert_eq!(restored.admins.len(), original.admins.len());
        assert_eq!(restored.relays.len(), original.relays.len());
        assert_eq!(restored.image_url(), original.image_url());
        assert_eq!(restored.image_key(), original.image_key());
    }

    #[test]
    fn test_extension_modification() {
        let mut ext = create_test_extension();
        let new_admin = Keys::generate().public_key();
        let original_admin_count = ext.admins.len();
        
        // Test adding admin
        ext.add_admin(new_admin);
        assert_eq!(ext.admins.len(), original_admin_count + 1);
        assert!(ext.admins.contains(&new_admin));
        
        // Test removing admin
        ext.remove_admin(&new_admin);
        assert_eq!(ext.admins.len(), original_admin_count);
        assert!(!ext.admins.contains(&new_admin));
        
        // Test setting name and description
        ext.set_name("New Name".to_string());
        ext.set_description("New Description".to_string());
        assert_eq!(ext.name(), "New Name");
        assert_eq!(ext.description(), "New Description");
    }

    #[test]
    fn test_extension_nostr_group_id_generation() {
        let ext1 = create_test_extension();
        let ext2 = create_test_extension();
        
        // Different extension instances should have different group IDs
        assert_ne!(ext1.nostr_group_id, ext2.nostr_group_id);
        
        // Group IDs should be 32 bytes
        assert_eq!(ext1.nostr_group_id.len(), 32);
        assert_eq!(ext2.nostr_group_id.len(), 32);
        
        // Test setting group ID
        let mut ext3 = create_test_extension();
        let custom_id = [0xAB; 32];
        ext3.set_nostr_group_id(custom_id);
        assert_eq!(ext3.nostr_group_id, custom_id);
    }

    #[test]
    fn test_extension_constants() {
        let ext = create_test_extension();
        assert_eq!(ext.extension_type(), NostrGroupDataExtension::EXTENSION_TYPE);
        assert_eq!(NostrGroupDataExtension::EXTENSION_TYPE, NOSTR_GROUP_DATA_EXTENSION_TYPE);
    }
}
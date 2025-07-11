//! Dialog MLS errors

use std::string::FromUtf8Error;
use std::{fmt, str};

use nostr::nips::nip44;
use nostr::types::url;
use nostr::util::hex;
use nostr::{event, key};
use openmls::credentials::errors::BasicCredentialError;
use openmls::error::LibraryError;
use openmls::extensions::errors::InvalidExtensionError;
use openmls::framing::errors::ProtocolMessageError;
use openmls::group::{
    AddMembersError, CommitToPendingProposalsError, CreateMessageError, ExportSecretError,
    MergePendingCommitError, NewGroupError, ProcessMessageError, RemoveMembersError, SelfUpdateError, WelcomeError,
};
use openmls::key_packages::errors::{KeyPackageNewError, KeyPackageVerifyError};
use openmls_traits::types::CryptoError;
use openmls_memory_storage::MemoryStorageError;
use crate::lmdb_storage_provider::LmdbStorageError;

/// Dialog MLS error
#[derive(Debug)]
pub enum Error {
    /// Hex error
    Hex(hex::Error),
    /// Keys error
    Keys(key::Error),
    /// Event error
    Event(event::Error),
    /// Event Builder error
    EventBuilder(event::builder::Error),
    /// NIP44 error
    NIP44(nip44::Error),
    /// Relay URL error
    RelayUrl(url::Error),
    /// TLS error
    Tls(tls_codec::Error),
    /// UTF8 error
    Utf8(str::Utf8Error),
    /// String from UTF8 error
    StringFromUtf8(FromUtf8Error),
    /// Crypto error
    Crypto(CryptoError),
    /// Generic OpenMLS error
    OpenMlsGeneric(LibraryError),
    /// Invalid extension error
    InvalidExtension(InvalidExtensionError),
    /// Basic credential error
    BasicCredential(BasicCredentialError),
    /// Key package new error
    KeyPackageNew(KeyPackageNewError),
    /// Key package verify error
    KeyPackageVerify(KeyPackageVerifyError),
    /// Welcome error
    Welcome(WelcomeError<CryptoError>),
    /// New group error
    NewGroup(NewGroupError<CryptoError>),
    /// Add members error
    AddMembers(AddMembersError<CryptoError>),
    /// Create message error
    CreateMessage(CreateMessageError),
    /// Process message error
    ProcessMessage(ProcessMessageError),
    /// Merge pending commit error
    MergePendingCommit(MergePendingCommitError<CryptoError>),
    /// Commit to pending proposals error
    CommitToPendingProposals(CommitToPendingProposalsError<CryptoError>),
    /// Self update error
    SelfUpdate(SelfUpdateError<CryptoError>),
    /// Export secret error
    ExportSecret(ExportSecretError),
    /// Protocol message error
    ProtocolMessage(ProtocolMessageError),
    /// Unexpected extension type
    UnexpectedExtensionType,
    /// Nostr group data extension not found
    NostrGroupDataExtensionNotFound,
    /// Memory storage error
    MemoryStorage(MemoryStorageError),
    /// LMDB storage error
    LmdbStorage(LmdbStorageError<heed::Error>),
    /// Unsupported message type
    UnsupportedMessage(String),
    /// Generic OpenMLS storage error
    GenericStorageError(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hex(e) => write!(f, "Hex: {e}"),
            Self::Keys(e) => write!(f, "Keys: {e}"),
            Self::Event(e) => write!(f, "Event: {e}"),
            Self::EventBuilder(e) => write!(f, "Event Builder: {e}"),
            Self::NIP44(e) => write!(f, "NIP44: {e}"),
            Self::RelayUrl(e) => write!(f, "Relay URL: {e}"),
            Self::Tls(e) => write!(f, "TLS: {e}"),
            Self::Utf8(e) => write!(f, "UTF8: {e}"),
            Self::StringFromUtf8(e) => write!(f, "String from UTF8: {e}"),
            Self::Crypto(e) => write!(f, "Crypto: {e}"),
            Self::OpenMlsGeneric(e) => write!(f, "OpenMLS Generic: {e}"),
            Self::InvalidExtension(e) => write!(f, "Invalid Extension: {e}"),
            Self::BasicCredential(e) => write!(f, "Basic Credential: {e}"),
            Self::KeyPackageNew(e) => write!(f, "Key Package New: {e}"),
            Self::KeyPackageVerify(e) => write!(f, "Key Package Verify: {e}"),
            Self::Welcome(e) => write!(f, "Welcome: {e}"),
            Self::NewGroup(e) => write!(f, "New Group: {e}"),
            Self::AddMembers(e) => write!(f, "Add Members: {e}"),
            Self::CreateMessage(e) => write!(f, "Create Message: {e}"),
            Self::ProcessMessage(e) => write!(f, "Process Message: {e}"),
            Self::MergePendingCommit(e) => write!(f, "Merge Pending Commit: {e}"),
            Self::CommitToPendingProposals(e) => write!(f, "Commit to Pending Proposals: {e}"),
            Self::SelfUpdate(e) => write!(f, "Self Update: {e}"),
            Self::ExportSecret(e) => write!(f, "Export Secret: {e}"),
            Self::ProtocolMessage(e) => write!(f, "Protocol Message: {e}"),
            Self::UnexpectedExtensionType => {
                write!(f, "Unexpected extension type")
            }
            Self::NostrGroupDataExtensionNotFound => {
                write!(f, "Nostr group data extension not found")
            }
            Self::MemoryStorage(e) => write!(f, "Memory Storage: {e}"),
            Self::LmdbStorage(e) => write!(f, "LMDB Storage: {e}"),
            Self::UnsupportedMessage(s) => write!(f, "Unsupported Message: {s}"),
            Self::GenericStorageError(s) => write!(f, "Generic Storage Error: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<hex::Error> for Error {
    fn from(e: hex::Error) -> Self {
        Self::Hex(e)
    }
}

impl From<key::Error> for Error {
    fn from(e: key::Error) -> Self {
        Self::Keys(e)
    }
}

impl From<event::Error> for Error {
    fn from(e: event::Error) -> Self {
        Self::Event(e)
    }
}

impl From<event::builder::Error> for Error {
    fn from(e: event::builder::Error) -> Self {
        Self::EventBuilder(e)
    }
}

impl From<nip44::Error> for Error {
    fn from(e: nip44::Error) -> Self {
        Self::NIP44(e)
    }
}

impl From<url::Error> for Error {
    fn from(e: url::Error) -> Self {
        Self::RelayUrl(e)
    }
}

impl From<tls_codec::Error> for Error {
    fn from(e: tls_codec::Error) -> Self {
        Self::Tls(e)
    }
}

impl From<str::Utf8Error> for Error {
    fn from(e: str::Utf8Error) -> Self {
        Self::Utf8(e)
    }
}

impl From<FromUtf8Error> for Error {
    fn from(e: FromUtf8Error) -> Self {
        Self::StringFromUtf8(e)
    }
}

impl From<CryptoError> for Error {
    fn from(e: CryptoError) -> Self {
        Self::Crypto(e)
    }
}

impl From<LibraryError> for Error {
    fn from(e: LibraryError) -> Self {
        Self::OpenMlsGeneric(e)
    }
}

impl From<InvalidExtensionError> for Error {
    fn from(e: InvalidExtensionError) -> Self {
        Self::InvalidExtension(e)
    }
}

impl From<BasicCredentialError> for Error {
    fn from(e: BasicCredentialError) -> Self {
        Self::BasicCredential(e)
    }
}

impl From<KeyPackageNewError> for Error {
    fn from(e: KeyPackageNewError) -> Self {
        Self::KeyPackageNew(e)
    }
}

impl From<KeyPackageVerifyError> for Error {
    fn from(e: KeyPackageVerifyError) -> Self {
        Self::KeyPackageVerify(e)
    }
}

impl From<WelcomeError<CryptoError>> for Error {
    fn from(e: WelcomeError<CryptoError>) -> Self {
        Self::Welcome(e)
    }
}

impl From<NewGroupError<CryptoError>> for Error {
    fn from(e: NewGroupError<CryptoError>) -> Self {
        Self::NewGroup(e)
    }
}

impl From<AddMembersError<CryptoError>> for Error {
    fn from(e: AddMembersError<CryptoError>) -> Self {
        Self::AddMembers(e)
    }
}

impl From<CreateMessageError> for Error {
    fn from(e: CreateMessageError) -> Self {
        Self::CreateMessage(e)
    }
}

impl From<ProcessMessageError> for Error {
    fn from(e: ProcessMessageError) -> Self {
        Self::ProcessMessage(e)
    }
}

impl From<MergePendingCommitError<CryptoError>> for Error {
    fn from(e: MergePendingCommitError<CryptoError>) -> Self {
        Self::MergePendingCommit(e)
    }
}

impl From<CommitToPendingProposalsError<CryptoError>> for Error {
    fn from(e: CommitToPendingProposalsError<CryptoError>) -> Self {
        Self::CommitToPendingProposals(e)
    }
}

impl From<SelfUpdateError<CryptoError>> for Error {
    fn from(e: SelfUpdateError<CryptoError>) -> Self {
        Self::SelfUpdate(e)
    }
}

impl From<ExportSecretError> for Error {
    fn from(e: ExportSecretError) -> Self {
        Self::ExportSecret(e)
    }
}

impl From<ProtocolMessageError> for Error {
    fn from(e: ProtocolMessageError) -> Self {
        Self::ProtocolMessage(e)
    }
}

impl From<MemoryStorageError> for Error {
    fn from(e: MemoryStorageError) -> Self {
        Self::MemoryStorage(e)
    }
}

impl From<LmdbStorageError<heed::Error>> for Error {
    fn from(e: LmdbStorageError<heed::Error>) -> Self {
        Self::LmdbStorage(e)
    }
}

impl From<NewGroupError<MemoryStorageError>> for Error {
    fn from(_e: NewGroupError<MemoryStorageError>) -> Self {
        // For now, just wrap all NewGroupError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<AddMembersError<MemoryStorageError>> for Error {
    fn from(_e: AddMembersError<MemoryStorageError>) -> Self {
        // For now, just wrap all AddMembersError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<MergePendingCommitError<MemoryStorageError>> for Error {
    fn from(_e: MergePendingCommitError<MemoryStorageError>) -> Self {
        // For now, just wrap all MergePendingCommitError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<SelfUpdateError<MemoryStorageError>> for Error {
    fn from(_e: SelfUpdateError<MemoryStorageError>) -> Self {
        // For now, just wrap all SelfUpdateError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<WelcomeError<MemoryStorageError>> for Error {
    fn from(_e: WelcomeError<MemoryStorageError>) -> Self {
        // For now, just wrap all WelcomeError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<RemoveMembersError<MemoryStorageError>> for Error {
    fn from(_e: RemoveMembersError<MemoryStorageError>) -> Self {
        // For now, just wrap all RemoveMembersError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

// LMDB storage error conversions
impl From<NewGroupError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: NewGroupError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all NewGroupError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<AddMembersError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: AddMembersError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all AddMembersError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<MergePendingCommitError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: MergePendingCommitError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all MergePendingCommitError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<SelfUpdateError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: SelfUpdateError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all SelfUpdateError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<WelcomeError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: WelcomeError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all WelcomeError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}

impl From<RemoveMembersError<LmdbStorageError<heed::Error>>> for Error {
    fn from(_e: RemoveMembersError<LmdbStorageError<heed::Error>>) -> Self {
        // For now, just wrap all RemoveMembersError as generic OpenMLS errors
        Self::UnexpectedExtensionType
    }
}
use dialog_mls::test_helpers::{
    create_test_group_with_members, get_test_crypto_provider, get_test_group_config,
    get_test_identity_a, get_test_identity_b, get_test_key_package, TestSetup,
};
use nostr::prelude::*;
use openmls::prelude::*;

#[tokio::test]
async fn test_signature_mismatch_debug() -> Result<()> {
    eprintln!("\n=== SIGNATURE MISMATCH DEBUG TEST ===\n");

    // Create Alice and Bob's identities
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    eprintln!("Alice nostr pubkey: {}", alice_keys.public_key);
    eprintln!("Bob nostr pubkey: {}", bob_keys.public_key);

    // Create providers with MemoryStorage that has persistence enabled
    let alice_provider = dialog_mls::crypto_provider::build_provider(true)?;
    let bob_provider = dialog_mls::crypto_provider::build_provider(true)?;

    // Create key packages
    eprintln!("\n--- Creating Bob's key package ---");
    let bob_kp = dialog_mls::key_packages::create_key_package(
        &bob_provider,
        bob_keys.public_key.clone(),
        dialog_mls::groups::default_lifetime()
    )?;
    
    let bob_kp_hash = bob_kp
        .hash_ref(alice_provider.crypto())
        .map_err(|e| anyhow::anyhow!("Failed to hash key package: {:?}", e))?;
    
    eprintln!("Bob's key package hash_ref: {:?}", bob_kp_hash);

    // Store Bob's key package in his own storage
    bob_provider
        .storage()
        .write_key_package(&bob_kp_hash, &bob_kp)
        .map_err(|e| anyhow::anyhow!("Failed to store key package: {:?}", e))?;

    // Create group with Alice
    eprintln!("\n--- Creating group with Alice ---");
    let group_id = GroupId::random(alice_provider.rand());
    
    let mut alice_group = MlsGroup::builder()
        .with_group_id(group_id.clone())
        .with_wire_format_policy(WireFormatPolicy::new(
            OutgoingWireFormatPolicy::AlwaysCiphertext,
            IncomingWireFormatPolicy::AlwaysCiphertext,
        ))
        .use_ratchet_tree_extension(true)
        .build(
            &alice_provider,
            &dialog_mls::signature::get_signature_keypair(&alice_keys),
            dialog_mls::groups::create_credential_with_key(alice_keys.public_key.clone()),
        )
        .map_err(|e| anyhow::anyhow!("Failed to create group: {:?}", e))?;

    eprintln!("Created group with ID: {:?}", group_id);
    eprintln!("Alice's leaf index: {:?}", alice_group.own_leaf_index());

    // Add Bob to the group
    eprintln!("\n--- Adding Bob to group ---");
    let (commit, welcome, _group_info) = alice_group
        .add_members(
            &alice_provider,
            &dialog_mls::signature::get_signature_keypair(&alice_keys),
            &[bob_kp.key_package().clone()],
        )
        .map_err(|e| anyhow::anyhow!("Failed to add members: {:?}", e))?;

    // Merge the commit
    alice_group
        .merge_staged_commit(&alice_provider, commit)
        .map_err(|e| anyhow::anyhow!("Failed to merge commit: {:?}", e))?;

    eprintln!("Alice's group epoch after add: {:?}", alice_group.epoch());

    // Now Bob processes the welcome
    eprintln!("\n--- Bob processing welcome ---");
    eprintln!("Welcome has {} secrets", welcome.secrets().len());
    
    let join_config = MlsGroupJoinConfig::builder()
        .wire_format_policy(WireFormatPolicy::new(
            OutgoingWireFormatPolicy::AlwaysCiphertext,
            IncomingWireFormatPolicy::AlwaysCiphertext,
        ))
        .use_ratchet_tree_extension(true)
        .build();

    // This should trigger the InvalidNodeSignature error
    let staged_welcome = match StagedWelcome::new_from_welcome(
        &bob_provider,
        &join_config,
        welcome,
        None,
    ) {
        Ok(sw) => {
            eprintln!("✅ StagedWelcome created successfully!");
            sw
        }
        Err(e) => {
            eprintln!("❌ StagedWelcome creation failed: {:?}", e);
            return Err(anyhow::anyhow!("Expected failure: {:?}", e));
        }
    };

    // If we get here, try to create the group
    let bob_group = staged_welcome
        .into_group(&bob_provider)
        .map_err(|e| anyhow::anyhow!("Failed to create group from welcome: {:?}", e))?;

    eprintln!("\n✅ Test completed successfully - no InvalidNodeSignature!");
    eprintln!("Bob's group epoch: {:?}", bob_group.epoch());
    eprintln!("Bob's leaf index: {:?}", bob_group.own_leaf_index());

    Ok(())
}
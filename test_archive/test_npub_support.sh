#!/bin/bash

echo "Testing npub support in dialog CLI..."

# Test values
HEX_PUBKEY="32e1827635450ebb3c5a7d12c1f8e7b2b514439ac10a67eef3d9fd9c5c68e245"
NPUB_PUBKEY="npub1xtsc5a34g58tkse508fue8n82d539wu6zz4xam3m8lvu43hguggs4nqvu6"

echo -e "\n1. Testing add-contact with hex:"
./target/debug/dialog_cli add-contact --pubkey "$HEX_PUBKEY" 2>&1 | grep -E "(Invalid|Adding contact)"

echo -e "\n2. Testing add-contact with npub:"
./target/debug/dialog_cli add-contact --pubkey "$NPUB_PUBKEY" 2>&1 | grep -E "(Invalid|Adding contact)"

echo -e "\n3. Testing get-profile with hex:"
./target/debug/dialog_cli get-profile --pubkey "$HEX_PUBKEY" 2>&1 | grep -E "(Invalid|Fetching profile)"

echo -e "\n4. Testing get-profile with npub:"
./target/debug/dialog_cli get-profile --pubkey "$NPUB_PUBKEY" 2>&1 | grep -E "(Invalid|Fetching profile)"

echo -e "\n5. Testing list-keypackages with hex:"
./target/debug/dialog_cli list-keypackages --pubkey "$HEX_PUBKEY" 2>&1 | grep -E "(Invalid|Listing key packages)"

echo -e "\n6. Testing list-keypackages with npub:"
./target/debug/dialog_cli list-keypackages --pubkey "$NPUB_PUBKEY" 2>&1 | grep -E "(Invalid|Listing key packages)"

echo -e "\nTesting comma-separated lists with mixed formats..."
MIXED_LIST="$HEX_PUBKEY,$NPUB_PUBKEY"

echo -e "\n7. Testing create-group with mixed member list:"
./target/debug/dialog_cli create-group --name "Test Group" --members "$MIXED_LIST" 2>&1 | grep -E "(Invalid|Creating group|members)"

echo -e "\n8. Testing add-members with mixed member list:"
./target/debug/dialog_cli add-members --group-id "testgroupid" --members "$MIXED_LIST" 2>&1 | grep -E "(Invalid|Adding|members)"

echo -e "\n9. Testing remove-member with npub:"
./target/debug/dialog_cli remove-member --group-id "testgroupid" --member "$NPUB_PUBKEY" 2>&1 | grep -E "(Invalid|Removing member)"

echo -e "\nAll tests completed!"
#\!/bin/bash

# Set up environment
export DIALOG_RELAY="ws://localhost:10547"
export ALICE_SK="8bf09b76fbf7fd003131a371b72fca81890534fa2506c62818691de33be64906"
export ALICE_PK="2859791dcdb1dde1df0d049afa03619f37a35207680af934492e9abec0d57f39"
export BOB_SK="eac6d8de8c6dc78b71246f8257d83f8825dfc9fecb49fedac9edb340b921a653"
export BOB_PK="29cfcbfb141e254ab1f9b03840fe940ebef8153f96bc2f9b13f304cf7dbb60af"

# Path to dialog_cli
DIALOG_CLI="./target/debug/dialog_cli"

echo "Setting up Alice..."
DIALOG_SECRET_KEY=$ALICE_SK $DIALOG_CLI connect
DIALOG_SECRET_KEY=$ALICE_SK $DIALOG_CLI publish-profile --name "Alice Test"
DIALOG_SECRET_KEY=$ALICE_SK $DIALOG_CLI add-contact $BOB_PK
DIALOG_SECRET_KEY=$ALICE_SK $DIALOG_CLI publish-keypackages

echo -e "\nSetting up Bob..."
DIALOG_SECRET_KEY=$BOB_SK $DIALOG_CLI connect
DIALOG_SECRET_KEY=$BOB_SK $DIALOG_CLI publish-profile --name "Bob Test"
DIALOG_SECRET_KEY=$BOB_SK $DIALOG_CLI add-contact $ALICE_PK
DIALOG_SECRET_KEY=$BOB_SK $DIALOG_CLI publish-keypackages

echo -e "\nCreating group as Alice..."
DIALOG_SECRET_KEY=$ALICE_SK $DIALOG_CLI create-group --name "Test Conversation"

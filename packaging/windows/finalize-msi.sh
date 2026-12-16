#!/bin/sh
# Bookworm's wixl 0.101 cannot compile UI, Environment or component conditions.
# msitools imports native MSI tables, keeping the same installer and no custom actions.
set -eu
msi="$1"
for table in packaging/windows/tables/*.idt; do
  msibuild "$msi" -i "$table"
done
msibuild "$msi" -q "UPDATE \`Component\` SET \`Condition\` = 'ADD_CLI_TO_PATH = 1' WHERE \`Component\` = 'CliPath'"
msibuild "$msi" -q "INSERT INTO \`InstallExecuteSequence\` (\`Action\`, \`Sequence\`) VALUES ('RemoveEnvironmentStrings', 3300)"
msibuild "$msi" -q "INSERT INTO \`InstallExecuteSequence\` (\`Action\`, \`Sequence\`) VALUES ('WriteEnvironmentStrings', 5200)"

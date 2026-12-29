#!/bin/bash
# The private Evolution Data Server for tests and experiments. It is kept with the address book reader
# (vendor/eds-contacts/rig), whose header lists the commands.
exec "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../vendor/eds-contacts/rig/test-eds.sh" "$@"

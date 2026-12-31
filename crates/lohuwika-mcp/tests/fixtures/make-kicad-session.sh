#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
# Builds kicad-10.0.8-session.txt with protoc from the KiCad 10.0.8 proto files
# (LoHuWiKa#021). Usage: make-kicad-session.sh <dir with KiCad's api/proto> > kicad-10.0.8-session.txt
# The KiCad proto files are GPL and stay outside this repository; only the encoded
# messages are kept here. ping_ok, version_10_0_8 and fork_info_unhandled of the kept file are recorded from a
# real KiCad (LoHuWiKa#334): put them back after a new run.
set -eu
KI="$1"
HERE="$(dirname "$0")"
INC="${PROTOBUF_INCLUDE:-/usr/include}"
TOK='header { kicad_token: "6f1b6a52-6f0e-4a8e-9a3c-0d0b2a1c3e10" }'
enc() {
    protoc -I "$KI" -I "$HERE" -I "$INC" --encode="$1" common/envelope.proto \
        common/commands/base_commands.proto lohuwika_eda_info.proto google/protobuf/empty.proto |
        od -An -v -tx1 | tr -d ' \n'
}
line() { printf '%s ' "$1"; enc "$2"; echo; }
echo "# KiCad IPC messages, encoded by protoc from the KiCad 10.0.8 proto files."
echo "# Not recorded from a running KiCad (LoHuWiKa#021, open point). Made by make-kicad-session.sh."
echo "# <name> <hex of the ApiRequest or ApiResponse>"
R=kiapi.common.ApiResponse
echo "$TOK status { status: AS_OK } message { [type.googleapis.com/google.protobuf.Empty] {} }" | line ping_ok $R
echo "$TOK status { status: AS_OK } message { [type.googleapis.com/kiapi.common.commands.GetVersionResponse] { version { major: 10 minor: 0 patch: 8 full_version: \"10.0.8\" } } }" | line version_10_0_8 $R
echo "$TOK status { status: AS_OK } message { [type.googleapis.com/kiapi.common.commands.GetVersionResponse] { version { major: 11 minor: 0 patch: 0 full_version: \"11.0.0\" } } }" | line version_11_0_0 $R
echo "$TOK status { status: AS_UNHANDLED error_message: \"no handler available for request of type kiapi.common.commands.GetLoHuWiKaEdaInfo\" }" | line fork_info_unhandled $R
echo "$TOK status { status: AS_OK } message { [type.googleapis.com/kiapi.common.commands.LoHuWiKaEdaInfo] { name: \"lohuwika-eda\" version: \"0.1.0\" kicad_version: \"10.0.8\" event_protocol: 0 ipc_extensions: \"schematic_edit\" } }" | line fork_info_eda $R
echo "$TOK status { status: AS_BUSY error_message: \"KiCad is busy and cannot respond to API requests right now\" }" | line busy $R
echo 'header { client_name: "lohuwika-mcp-test" } message { type_url: "type.googleapis.com/kiapi.common.commands.Ping" }' | line request_ping kiapi.common.ApiRequest
echo 'header { kicad_token: "abc" client_name: "lohuwika-mcp-test" } message { type_url: "type.googleapis.com/kiapi.common.commands.GetVersion" }' | line request_get_version kiapi.common.ApiRequest

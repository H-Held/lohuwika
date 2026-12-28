#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
# Builds kicad-10.0.8-checks.txt with protoc from the KiCad 10.0.8 proto files
# (LoHuWiKa#024): inner messages of the DRC and ERC tools, without the envelope.
# Usage: make-kicad-checks.sh <dir with KiCad's api/proto> > kicad-10.0.8-checks.txt
# The KiCad proto files are GPL and stay outside this repository; only the encoded
# messages are kept here.
set -eu
KI="$1"
INC="${PROTOBUF_INCLUDE:-/usr/include}"
enc() {
    protoc -I "$KI" -I "$INC" --encode="$1" common/commands/editor_commands.proto \
        common/commands/base_commands.proto common/commands/project_commands.proto |
        od -An -v -tx1 | tr -d ' \n'
}
line() { printf '%s ' "$1"; enc "kiapi.common.commands.$2"; echo; }
DOC='type: DOCTYPE_PCB board_filename: "demo.kicad_pcb" project { name: "demo" path: "/work/demo" }'
echo "# Inner KiCad IPC messages of run_drc and run_erc, encoded by protoc from the KiCad 10.0.8"
echo "# proto files. Not recorded from a running KiCad (LoHuWiKa#334). Made by make-kicad-checks.sh."
echo "# <name> <hex of the inner message>"
echo 'type: DOCTYPE_PCB' | line get_open_documents_pcb GetOpenDocuments
echo 'type: DOCTYPE_SCHEMATIC' | line get_open_documents_sch GetOpenDocuments
echo "documents { $DOC }" | line open_documents_pcb GetOpenDocumentsResponse
echo 'documents { type: DOCTYPE_SCHEMATIC board_filename: "demo.kicad_sch" }' | line open_documents_sch GetOpenDocumentsResponse
echo '' | line open_documents_none GetOpenDocumentsResponse
echo "document { $DOC } path: \"/tmp/x/demo.kicad_pcb\" options { include_project: true }" | line save_copy SaveCopyOfDocument
echo 'binary_name: "kicad-cli"' | line get_binary_path GetKiCadBinaryPath
echo 'path: "/usr/bin/kicad-cli"' | line binary_path PathResponse
echo 'document { type: DOCTYPE_PROJECT } text: "${KIPRJMOD}" text: "${PROJECTNAME}" expand_env_vars: true' | line expand_project ExpandTextVariables
echo 'text: "/work/demo" text: "demo"' | line expanded_project ExpandTextVariablesResponse

#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
# Builds kicad-10.0.8-activity.txt with protoc from the KiCad 10.0.8 proto files
# (LoHuWiKa#026): the poll requests as lohuwika-mcp must send them, and items as KiCad
# sends them. Usage: make-activity-fixture.sh <dir with KiCad's api/proto> > kicad-10.0.8-activity.txt
# The KiCad proto files are GPL and stay outside this repository; only the encoded
# messages are kept here.
set -eu
KI="$1"
INC="${PROTOBUF_INCLUDE:-/usr/include}"
enc() {
    protoc -I "$KI" -I "$INC" --encode="$1" common/commands/editor_commands.proto \
        board/board_types.proto common/types/base_types.proto |
        od -An -v -tx1 | tr -d ' \n'
}
line() { printf '%s ' "$1"; enc "$2"; echo; }
T=kiapi.board.types
C=kiapi.common.commands
DOC='type: DOCTYPE_PCB board_filename: "demo.kicad_pcb" project { name: "demo" path: "/fixture/demo" }'
FP='id { value: "11111111-1111-4111-8111-111111111111" } position { x_nm: 102100000 y_nm: -55000000 } orientation { value_degrees: 90 } layer: BL_F_Cu locked: LS_UNLOCKED reference_field { name: "Reference" text { text { text: "R5" } } } value_field { name: "Value" text { text { text: "10k" } } }'
echo "# KiCad 10.0.8 poll requests and items, encoded by protoc from the KiCad 10.0.8 proto files."
echo "# Not recorded from a running KiCad (LoHuWiKa#026; recording: LoHuWiKa#334). Made by make-activity-fixture.sh."
echo "# <name> <hex of the message>"
echo 'type: DOCTYPE_PCB' | line get_open_documents_pcb $C.GetOpenDocuments
echo "documents { $DOC }" | line open_documents_demo $C.GetOpenDocumentsResponse
echo "$DOC" | line doc_demo kiapi.common.types.DocumentSpecifier
echo "header { document { $DOC } } types: [KOT_PCB_FOOTPRINT, KOT_PCB_TRACE, KOT_PCB_VIA, KOT_PCB_ARC]" | line get_items_polled_demo $C.GetItems
echo "header { document { $DOC } }" | line get_selection_demo $C.GetSelection
echo "$FP" | line fp_r5 $T.FootprintInstance
echo 'id { value: "33333333-3333-4333-8333-333333333333" } start { x_nm: 40000000 y_nm: 40000000 } end { x_nm: 45000000 y_nm: 40000000 } width { value_nm: 250000 } locked: LS_UNLOCKED layer: BL_F_Cu net { name: "GND" }' | line track_gnd $T.Track
echo 'id { value: "44444444-4444-4444-8444-444444444444" } position { x_nm: 70000000 y_nm: 40000000 } pad_stack { type: PST_NORMAL } locked: LS_UNLOCKED net { name: "VCC" } type: VT_THROUGH' | line via_vcc $T.Via
echo 'id { value: "66666666-6666-4666-8666-666666666666" } start { x_nm: 1000000 y_nm: 0 } mid { x_nm: 2000000 y_nm: 1000000 } end { x_nm: 3000000 y_nm: 0 } width { value_nm: 200000 } locked: LS_LOCKED layer: BL_B_Cu net { name: "SIG" }' | line arc_sig $T.Arc
echo 'id { value: "77777777-7777-4777-8777-777777777777" } number: "1"' | line pad_1 $T.Pad
echo "items { [type.googleapis.com/$T.FootprintInstance] { $FP } } items { [type.googleapis.com/$T.Pad] { id { value: \"77777777-7777-4777-8777-777777777777\" } number: \"1\" } }" | line selection_r5_pad $C.SelectionResponse
echo "header { document { $DOC } } status: IRS_OK items { [type.googleapis.com/$T.FootprintInstance] { $FP } }" | line items_r5 $C.GetItemsResponse

#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
# Builds kicad-10.0.8-board.txt with protoc from the KiCad 10.0.8 proto files
# (LoHuWiKa#022): board items of the fake KiCad and the expected bytes of requests.
# Usage: make-board-fixture.sh <dir with KiCad's api/proto> > kicad-10.0.8-board.txt
# The KiCad proto files are GPL and stay outside this repository; only the encoded
# messages are kept here.
set -eu
KI="$1"
INC="${PROTOBUF_INCLUDE:-/usr/include}"
enc() {
    protoc -I "$KI" -I "$INC" --encode="$1" common/commands/editor_commands.proto \
        board/board_commands.proto board/board_types.proto common/types/base_types.proto |
        od -An -v -tx1 | tr -d ' \n'
}
line() { printf '%s ' "$1"; enc "$2"; echo; }
T=kiapi.board.types
C=kiapi.common.commands
DOC='type: DOCTYPE_PCB board_filename: "demo.kicad_pcb" project { name: "demo" path: "/fixture/demo" }'
ATTR='attributes { horizontal_alignment: HA_CENTER vertical_alignment: VA_CENTER line_spacing: 1 stroke_width { value_nm: 150000 } visible: true keep_upright: true size { x_nm: 1000000 y_nm: 1000000 } }'
fp() { # id x_nm ref locked
    cat <<END
id { value: "$1" } position { x_nm: $2 y_nm: 50000000 } orientation { } layer: BL_F_Cu locked: $4
definition {
  id { library_nickname: "Resistor_SMD" entry_name: "R_0603_1608Metric" }
  items { [type.googleapis.com/$T.Pad] {
    id { value: "$1-p1" } number: "1" net { name: "GND" } type: PT_SMD
    pad_stack { type: PST_NORMAL layers: [BL_F_Cu, BL_F_Mask, BL_F_Paste]
      drill { start_layer: BL_F_Cu end_layer: BL_B_Cu shape: DS_CIRCLE }
      unconnected_layer_removal: ULR_KEEP
      copper_layers { layer: BL_F_Cu shape: PSS_ROUNDRECT size { x_nm: 800000 y_nm: 950000 } corner_rounding_ratio: 0.25 }
      angle { } }
    position { x_nm: $(($2 - 825000)) y_nm: 50000000 } } }
  items { [type.googleapis.com/$T.BoardGraphicShape] {
    shape { attributes { stroke { width { value_nm: 50000 } style: SLS_SOLID } fill { fill_type: GFT_UNFILLED } }
      rectangle { top_left { x_nm: $(($2 - 1480000)) y_nm: 49270000 } bottom_right { x_nm: $(($2 + 1480000)) y_nm: 50730000 } } }
    layer: BL_F_CrtYd id { value: "$1-s1" } } }
}
reference_field { name: "Reference" text { id { value: "$1-r" } text { position { x_nm: $2 y_nm: 48570000 } $ATTR text: "$3" } layer: BL_F_SilkS } visible: true }
value_field { name: "Value" text { id { value: "$1-v" } text { position { x_nm: $2 y_nm: 51430000 } $ATTR text: "10k" } layer: BL_F_Fab } visible: true }
attributes { mounting_style: FMS_SMD }
END
}
echo "# KiCad 10.0.8 board items and requests, encoded by protoc from the KiCad 10.0.8 proto files."
echo "# Not recorded from a running KiCad (LoHuWiKa#022; recording: LoHuWiKa#334). Made by make-board-fixture.sh."
echo "# <name> <hex of the message>"
fp 11111111-1111-4111-8111-111111111111 50000000 R1 LS_UNLOCKED | line fp_r1 $T.FootprintInstance
fp 22222222-2222-4222-8222-222222222222 60000000 R2 LS_LOCKED | line fp_r2_locked $T.FootprintInstance
echo 'id { value: "33333333-3333-4333-8333-333333333333" } start { x_nm: 40000000 y_nm: 40000000 } end { x_nm: 45000000 y_nm: 40000000 } width { value_nm: 250000 } locked: LS_UNLOCKED layer: BL_F_Cu net { name: "GND" }' | line track_gnd $T.Track
echo 'id { value: "55555555-5555-4555-8555-555555555555" } start { x_nm: 40000000 y_nm: 45000000 } end { x_nm: 45000000 y_nm: 45000000 } width { value_nm: 250000 } locked: LS_LOCKED layer: BL_B_Cu net { name: "VCC" }' | line track_locked $T.Track
echo 'id { value: "44444444-4444-4444-8444-444444444444" } position { x_nm: 70000000 y_nm: 40000000 } pad_stack { type: PST_NORMAL drill { start_layer: BL_F_Cu end_layer: BL_B_Cu diameter { x_nm: 300000 y_nm: 300000 } shape: DS_CIRCLE } unconnected_layer_removal: ULR_KEEP copper_layers { layer: BL_F_Cu shape: PSS_CIRCLE size { x_nm: 600000 y_nm: 600000 } } } locked: LS_UNLOCKED net { name: "VCC" } type: VT_THROUGH' | line via_vcc $T.Via
# Requests as lohuwika-mcp must send them (the new track and via use fixed ids here).
echo 'id { value: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa" } start { x_nm: 10000000 y_nm: -5500000 } end { x_nm: 20000000 y_nm: -5500000 } width { value_nm: 300000 } locked: LS_UNLOCKED layer: BL_In1_Cu net { name: "GND" }' | line track_new $T.Track
echo 'id { value: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb" } position { x_nm: 70000000 y_nm: 40000000 } pad_stack { type: PST_NORMAL drill { start_layer: BL_F_Cu end_layer: BL_B_Cu diameter { x_nm: 300000 y_nm: 300000 } shape: DS_CIRCLE } unconnected_layer_removal: ULR_KEEP copper_layers { layer: BL_F_Cu shape: PSS_CIRCLE size { x_nm: 600000 y_nm: 600000 } } } locked: LS_UNLOCKED net { name: "VCC" } type: VT_THROUGH' | line via_new $T.Via
echo "$DOC" | line doc_demo kiapi.common.types.DocumentSpecifier
echo 'type: DOCTYPE_PCB' | line get_open_documents_pcb $C.GetOpenDocuments
echo "documents { $DOC }" | line open_documents_demo $C.GetOpenDocumentsResponse
echo "header { document { $DOC } }" | line begin_commit_demo $C.BeginCommit
echo "id { value: \"c0ffee00-0000-4000-8000-000000000001\" } action: CMA_COMMIT message: \"lohuwika-mcp: pcb_add_via\" header { document { $DOC } }" | line end_commit_demo $C.EndCommit
echo "id { value: \"c0ffee00-0000-4000-8000-000000000001\" } action: CMA_DROP header { document { $DOC } }" | line end_commit_drop_demo $C.EndCommit
echo "header { document { $DOC } } items { value: \"33333333-3333-4333-8333-333333333333\" }" | line get_items_by_id_demo $C.GetItemsById
echo "header { document { $DOC } } types: [KOT_PCB_FOOTPRINT]" | line get_items_footprints_demo $C.GetItems
echo "board { $DOC }" | line get_nets_demo kiapi.board.commands.GetNets
echo 'nets { code { value: 1 } name: "GND" } nets { code { value: 2 } name: "VCC" }' | line nets_demo kiapi.board.commands.NetsResponse
echo "header { document { $DOC } } item_ids { value: \"33333333-3333-4333-8333-333333333333\" }" | line delete_items_demo $C.DeleteItems
echo 'id { value: "c0ffee00-0000-4000-8000-000000000001" }' | line begin_commit_response $C.BeginCommitResponse

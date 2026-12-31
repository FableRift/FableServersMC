#!/bin/bash
cd /home/vilem/Projects/3.apps/FableServersMC/src-tauri
cargo check
cd ..
npm run tauri build

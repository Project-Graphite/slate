# Notices

| Part | From | Licence |
| --- | --- | --- |
| `models/language.gguf` | [LFM2.5-350M](https://huggingface.co/LiquidAI/LFM2.5-350M) by Liquid AI, trained further on Slate's tasks by Project Graphite | [LFM Open License 1.0](licences/LFM-Open-License-1.0.txt). A company with a yearly revenue of 10 million dollars or more needs its own licence from Liquid AI |
| `talk.gguf`, downloaded when you ask for it | [LFM2.5-1.2B-Instruct](https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF) by Liquid AI, unchanged | [LFM Open License 1.0](licences/LFM-Open-License-1.0.txt), as above |
| `models/words.gguf` | [all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) by the Sentence Transformers project, trained further on Slate's tasks by Project Graphite | [Apache 2.0](licences/Apache-2.0.txt) |
| `models/llama-server.exe` and its libraries | [llama.cpp](https://github.com/ggml-org/llama.cpp) b13710, unchanged | [MIT](licences/llama.cpp-MIT.txt) |
| `models/voice` | [Phonon 31M English](https://huggingface.co/gradium/phonon-31m-en) and six of its [voices](https://huggingface.co/gradium/phonon-voices) by Gradium, unchanged | [Apache 2.0](licences/Apache-2.0.txt) |
| `models/libomp.dll` | [LLVM OpenMP](https://openmp.llvm.org), unchanged, as shipped with llama.cpp | [Apache 2.0 with LLVM exceptions](licences/LLVM-OpenMP.txt) |

Rust libraries: ptts and xn, which speak, serde, serde_json, ureq and windows. Each keeps its own licence. Their texts are in `LICENCES.txt` in the mod's folder.

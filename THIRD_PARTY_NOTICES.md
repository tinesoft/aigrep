# Third-party notices

aigrep's secret-redaction rules (`crates/aigrep-core/src/redact.rs`) copy or adapt regexes from
the projects below. Their licences require these notices in every copy of aigrep.

## gitleaks

<https://github.com/gitleaks/gitleaks> · MIT License

```text
Copyright (c) 2019 Zachary Rice

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## ripsecrets

<https://github.com/sirwart/ripsecrets> · MIT License

```text
Copyright 2022 Brian Smith

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Semantic models

Semantic search (`aigrep index --semantic`) uses one of two Semantic models. Neither is part of
aigrep's binaries or packages: aigrep downloads the one you choose from its `semantic-models-v1`
GitHub release, after you confirm. Each download is converted to f16 by
`tools/scripts/semantic-models.mjs` and carries the model's full licence (`LICENSE`) and a `NOTICE`
naming its source revision and that change. The pinned revisions are in
`crates/aigrep-core/semantic-models.json`.

- **english**: [snowflake-arctic-embed-xs](https://huggingface.co/Snowflake/snowflake-arctic-embed-xs)
  by Snowflake · Apache License 2.0
- **multilingual**: [multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small)
  by intfloat (Microsoft) · MIT License, Copyright (c) Microsoft Corporation

## gemm-common

<https://github.com/sarah-ek/gemm> · MIT License

aigrep builds a patched copy of gemm-common 0.19.0 (a dependency of candle, which runs the
Semantic models), in `vendor/gemm-common`: four `target_feature` attributes added so it builds for
aarch64 Linux. `vendor/gemm-common/PATCHED.md` lists them; `vendor/gemm-common/LICENSE` holds its
licence, Copyright (c) 2021 sarah.

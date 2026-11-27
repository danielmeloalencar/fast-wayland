# Terceiros — atribuições

## Smithay `smallvil` v0.7.0 (MIT)

Os arquivos do Spike S1 em `crates/fw-compositor/src/` (`state.rs`, `input.rs`, `winit.rs`,
`handlers/*.rs`) são adaptados de <https://github.com/Smithay/smithay/tree/v0.7.0/smallvil>,
copyright (c) 2019–2025 Smithay contributors, licenciado sob MIT:

> Permission is hereby granted, free of charge, to any person obtaining a copy of this
> software and associated documentation files (the "Software"), to deal in the Software
> without restriction, including without limitation the rights to use, copy, modify,
> merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
> permit persons to whom the Software is furnished to do so, subject to the following
> conditions: the above copyright notice and this permission notice shall be included
> in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED.

Mudanças em relação ao original: renomeação para `FwState`, remoção de grabs de
arrasto/redimensionamento, tratamento de erros sem `unwrap` em runtime, movimento
programático via `FwState::move_first_window` (tecla F2) e logging com `tracing`.

# Provider icons

OpenAI, DeepSeek, OpenRouter, Gemini and Ollama SVGs are copied from
[yetone/magpie](https://github.com/yetone/magpie/tree/0f88e6d4bf4bea8808b0af7ceda1aee6996c45d0/site/public/icons).
See `LICENSE-magpie` (MIT).

Alibaba Cloud, Qwen and SiliconCloud SVGs are from
[Lobe Icons](https://github.com/lobehub/lobe-icons/tree/5034719d101444e1e5931831bdc1a858c9111f8a/packages/static-svg/icons),
which supplies these brand marks absent from Magpie's directory.
See `LICENSE-lobe-icons` (MIT). Brand marks remain their owners' trademarks.

`custom.svg` is the application's generic connector mark.

The checked-in 72px PNGs are generated from these SVGs by
`scripts/build-provider-icons.sh` and embedded in the executable. No network
requests or source paths are needed to display them. The monochrome SVGs
use `currentColor`, rendered in the application's dark foreground color.

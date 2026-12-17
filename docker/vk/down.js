#!/usr/bin/env -S bun

import { $ } from 'zx'

await $`docker rm -f base0-vk`.quiet().nothrow()
await $`docker network rm base0`.quiet().nothrow()
console.log(
  'stopped base0 Valkey container (data under docker/vk/data is kept)'
)

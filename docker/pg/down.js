#!/usr/bin/env -S bun

import { $ } from 'zx'

await $`docker rm -f base0-db base0-pgadmin`.quiet().nothrow()
await $`docker network rm base0`.quiet().nothrow()
console.log('stopped base0 PG containers (data under docker/pg/data is kept)')

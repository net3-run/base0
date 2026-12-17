#!/usr/bin/env -S bun

import { $ } from 'zx'
import yargs from 'yargs'
import { hideBin } from 'yargs/helpers'
import { existsSync } from 'node:fs'
import { buildImage } from './up/build.js'
import { loadEnv } from './up/env.js'
import { startDb } from './up/db.js'
import { prepareNetwork } from './up/network.js'
import { startPgadmin } from './up/pgadmin.js'
import { CLI, ROOT } from './up/const.js'

// Dagger host paths are relative to the process working directory.
process.chdir(ROOT)

// Reuse the cached CLI when present; otherwise let the SDK provision it.
if (existsSync(CLI)) {
  process.env._EXPERIMENTAL_DAGGER_CLI_BIN = CLI
}

const argv = await yargs(hideBin(process.argv))
  .usage('$0 [options]')
  .option('open', {
    type: 'boolean',
    default: true,
    describe: 'open pgAdmin in the browser (use --no-open to disable)'
  })
  .help()
  .alias('help', 'h')
  .parse()

const env = await loadEnv()

console.log('==> build PostgreSQL image with anydb_pgext')
await buildImage(env)

await prepareNetwork()
await startDb(env)

const pgadmin_url = `http://127.0.0.1:${env.pgadmin_port}/`
console.log(`pgAdmin: ${pgadmin_url} (${env.pgadmin_lang})`)
console.log(
  `DSN: postgres://${env.db_user}@127.0.0.1:${env.db_port}/${env.db_name} (password in docker/pg/.env)`
)
await startPgadmin(env)
if (argv.open && process.platform === 'darwin') {
  await $`open ${pgadmin_url}`.nothrow()
}

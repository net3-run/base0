import { $ } from 'zx'
import { DB_CONTAINER, NETWORK, PGADMIN_CONTAINER } from './const.js'

export async function prepareNetwork() {
  await $`docker rm -f ${DB_CONTAINER} ${PGADMIN_CONTAINER}`.quiet().nothrow()
  if (
    (await $`docker network inspect ${NETWORK}`.quiet().nothrow()).exitCode !==
    0
  ) {
    await $`docker network create ${NETWORK}`
  }
}

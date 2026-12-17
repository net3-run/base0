import { $ } from 'zx'
import { setTimeout as sleep } from 'node:timers/promises'
import path from 'node:path'
import { DB_CONTAINER, DIR, IMAGE, NETWORK } from './const.js'

export async function startDb({ db_user, db_password, db_name, db_port }) {
  console.log('==> start database')
  await $`docker run -d --name ${DB_CONTAINER} --network ${NETWORK} --network-alias db \
    -p 127.0.0.1:${db_port}:5432 \
    -e POSTGRES_USER=${db_user} \
    -e POSTGRES_PASSWORD=${db_password} \
    -e POSTGRES_DB=${db_name} \
    -v ${path.join(DIR, 'data', 'pg')}:/var/lib/postgresql \
    ${IMAGE} postgres -c listen_addresses=*`

  for (let i = 0; i < 180; i += 1) {
    const out =
      await $`docker inspect --format {{.State.Health.Status}}:{{.State.Status}} ${DB_CONTAINER}`
        .quiet()
        .nothrow()
        .text()
    const [health, state] = out.trim().split(':')
    if (health === 'healthy') {
      break
    }
    if (health === 'unhealthy' || state === 'exited') {
      await $`docker logs --tail 80 ${DB_CONTAINER}`.nothrow()
      throw new Error(`database container is ${health}/${state}`)
    }
    if (i === 179) {
      await $`docker logs --tail 80 ${DB_CONTAINER}`.nothrow()
      throw new Error('database container did not become healthy')
    }
    await sleep(1000)
  }

  // Keep an existing data directory's password in sync with docker/.env.
  await $`docker exec -i ${DB_CONTAINER} psql -h /run/postgresql -U ${db_user} -d postgres -v ON_ERROR_STOP=1 -c ${`ALTER USER "${db_user.replaceAll('"', '""')}" PASSWORD '${db_password.replaceAll("'", "''")}'`}`

  const has_db = (
    await $`docker exec -i ${DB_CONTAINER} psql -h /run/postgresql -U ${db_user} -d postgres -tAc ${`SELECT 1 FROM pg_database WHERE datname = '${db_name.replaceAll("'", "''")}'`}`.text()
  ).trim()
  if (has_db !== '1') {
    await $`docker exec -i ${DB_CONTAINER} psql -h /run/postgresql -U ${db_user} -d postgres -v ON_ERROR_STOP=1 -c ${`CREATE DATABASE "${db_name.replaceAll('"', '""')}"`}`
  }
}

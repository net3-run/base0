import { realpathSync } from 'node:fs'
import path from 'node:path'
import { connect } from '@dagger.io/dagger'
import { DIR, IMAGE, PGRX_VERSION, ROOT } from './const.js'

export async function buildImage({ db_user, db_name }) {
  const rustup_dist = 'https://mirrors.tuna.tsinghua.edu.cn/rustup'
  const cargo_mirror =
    'sparse+https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/'

  await connect(
    async (dag) => {
      // Preserve the plugin's ../../core/int dependency and workspace metadata.
      const plugin = realpathSync(path.join(DIR, 'pgext'))
      const anydb = dag.host().directory(path.resolve(plugin, '../..'), {
        include: [
          'plugin/pgext/**',
          'core/int/**',
          'Cargo.toml',
          'Cargo.lock',
          'rust-toolchain.toml'
        ],
        exclude: ['**/target', '**/i18n']
      })

      const build = dag
        .container()
        .from('postgres:19')
        .withEnvVariable('DEBIAN_FRONTEND', 'noninteractive')
        .withEnvVariable('RUSTUP_DIST_SERVER', rustup_dist)
        .withEnvVariable(
          'PATH',
          '/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/lib/postgresql/19/bin'
        )
        .withMountedCache('/root/.cargo', dag.cacheVolume('base0-cargo-debian'))
        .withMountedCache(
          '/root/.rustup',
          dag.cacheVolume('base0-rustup-debian')
        )
        .withExec([
          '/bin/sh',
          '-c',
          "sed -i 's|http://deb.debian.org/debian|http://mirrors.tuna.tsinghua.edu.cn/debian|g' /etc/apt/sources.list.d/debian.sources; sed -i 's|http://apt.postgresql.org/pub/repos/apt|http://mirrors.aliyun.com/postgresql/repos/apt|g' /etc/apt/sources.list.d/pgdg.list"
        ])
        .withExec(['apt-get', 'update'])
        .withExec([
          'apt-get',
          'install',
          '-y',
          '--no-install-recommends',
          'ca-certificates',
          'curl',
          'build-essential',
          'pkg-config',
          'xz-utils',
          'libssl-dev',
          'libclang-dev',
          'clang',
          'postgresql-server-dev-19'
        ])
        .withExec([
          '/bin/sh',
          '-c',
          'set -e; curl -f --proto =https --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh; sh /tmp/rustup.sh -y --profile minimal --default-toolchain nightly; cargo --version'
        ])
        .withExec([
          '/bin/sh',
          '-c',
          `mkdir -p /root/.cargo && printf '%s\\n' '[source.crates-io]' 'replace-with = "mirror"' '' '[source.mirror]' 'registry = "${cargo_mirror}"' > /root/.cargo/config.toml`
        ])
        .withExec([
          '/bin/sh',
          '-c',
          `cargo pgrx --version 2>/dev/null | grep -q "cargo-pgrx ${PGRX_VERSION}" || cargo install cargo-pgrx --version ${PGRX_VERSION} --locked`
        ])
        .withExec([
          '/bin/sh',
          '-c',
          'test -f /root/.pgrx/config.toml || cargo pgrx init --no-run --pg19 "$(command -v pg_config)"'
        ])
        .withDirectory('/src/anydb', anydb)
        .withMountedCache(
          '/src/anydb/plugin/pgext/target',
          dag.cacheVolume('base0-pgext-target')
        )
        .withWorkdir('/tmp')
        .withExec([
          'cargo',
          'pgrx',
          'package',
          '--out-dir',
          '/opt/pgext',
          '--manifest-path',
          '/src/anydb/plugin/pgext/Cargo.toml',
          '--pg-config',
          '/usr/bin/pg_config'
        ])

      const runtime = dag
        .container()
        .from('postgres:19')
        .withDirectory('/usr', build.directory('/opt/pgext/usr'))
        .withFile(
          '/docker-entrypoint-initdb.d/pgext.sql',
          dag.host().file(path.join(ROOT, 'sql/ddl/ext.sql'))
        )
        .withDockerHealthcheck(
          ['pg_isready', '-h', '127.0.0.1', '-U', db_user, '-d', db_name],
          {
            interval: '2s',
            timeout: '5s',
            retries: 30,
            startPeriod: '10s'
          }
        )
        .withExposedPort(5432)

      // exportImage returns Void. Request it directly so the SDK does not
      // try to flatten an empty response into a scalar.
      await dag
        .getGQLClient()
        .request(
          'query ExportImage($id: ContainerID!, $name: String!) { loadContainerFromID(id: $id) { exportImage(name: $name) } }',
          { id: await runtime.id(), name: IMAGE }
        )
    },
    { LogOutput: process.stderr }
  )
}

const { spawnSync } = require('node:child_process');

const biome = (options, stdio) =>
  spawnSync(`biome check ${options} .`, { shell: true, encoding: 'utf8', stdio });

const { status } = biome('--error-on-warnings', 'inherit');
// Biome has no option to fail on its lowest level, "info".
const { summary } = JSON.parse(biome('--reporter=json', 'pipe').stdout);
process.exitCode = status || (summary.infos > 0 ? 1 : 0);

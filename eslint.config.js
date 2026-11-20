'use strict';
const js = require('@eslint/js');
const globals = require('globals');

const rules = {
  'no-unused-vars': ['error', { args: 'none', caughtErrors: 'none' }],
  'no-empty': ['error', { allowEmptyCatch: true }],
  eqeqeq: ['error', 'smart'],
  'prefer-const': 'error',
  'no-var': 'off',
};

module.exports = [
  { ignores: ['web/**', 'engine/**', 'release/**', 'node_modules/**', '.cache/**'] },
  js.configs.recommended,
  {
    // main process, preload and the unit tests: Node, CommonJS
    files: ['src/main/**/*.js', 'src/preload/**/*.js', 'tests/*.test.js', 'eslint.config.js'],
    languageOptions: { ecmaVersion: 2024, sourceType: 'commonjs', globals: { ...globals.node } },
    rules,
  },
  {
    // the layer the pages load: browser ES modules (boot.js is a classic script)
    files: ['src/desktop/**/*.js'],
    languageOptions: { ecmaVersion: 2024, sourceType: 'module', globals: { ...globals.browser } },
    rules,
  },
  { files: ['src/desktop/boot.js'], languageOptions: { sourceType: 'script' } },
  {
    files: ['scripts/**/*.mjs', 'tests/**/*.mjs'],
    languageOptions: { ecmaVersion: 2024, sourceType: 'module', globals: { ...globals.node, ...globals.browser } },
    rules,
  },
];

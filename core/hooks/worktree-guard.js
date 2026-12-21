'use strict';
const path = require('path');
const { run } = require('./kf-bridge');

run('worktree', path.resolve(__dirname, '..', '..'));

'use strict';
const path = require('path');
const { run } = require('./kf-bridge');

run('branch', path.resolve(__dirname, '..', '..'));

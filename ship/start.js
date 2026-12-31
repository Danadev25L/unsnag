#!/usr/bin/env node
// Starts the program for this computer. It is in a small package of its own, and npm installs only the one that fits.
'use strict';
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { join } = require('node:path');
const { isatty } = require('node:tty');
const { name, version, optionalDependencies: all } = require('../package.json');

const windows = process.platform === 'win32';
const part = `${name}-${process.platform}-${process.arch}`;
const args = process.argv.slice(2);

/** Where is it? If it is not there, somebody has to know what to do. */
function find() {
  try {
    return require.resolve(`${part}/${name}${windows ? '.exe' : ''}`);
  } catch {
    // In a project, the folder above the first node_modules has a package.json. The one of npx has it, too.
    const project = !/[\\/]_npx[\\/]/.test(__dirname) && existsSync(join(__dirname.split(/[\\/]node_modules[\\/]/)[0], 'package.json'));
    const again = `npm i ${project ? '' : '-g '}${name}@${version} --include=optional`;
    console.error(all[part]
      ? `The program itself is missing, because the optional package ${part} was not installed. Please install ${name} once more: ${again}`
      : `There is no ${name} for this system (${process.platform} ${process.arch}), only for ${Object.keys(all).map((p) => p.slice(name.length + 1)).join(', ')}.`);
    process.exit(1);
  }
}

/** Newer versions of Node can make room for the program: then it runs as if Node had never been there. */
function become(program) {
  // Bun can do it as well, but then Ctrl-C does not reach the program.
  if (windows || !process.execve || process.versions.bun) return;
  process.execve(program, [program, ...args], process.env);
}

/** Otherwise Node stays, hands on every signal, and ends the way the program has ended. */
function stay(program) {
  // Ctrl-C reaches everybody at this keyboard, so the program knows it already.
  const keyboard = windows || [0, 1, 2].some((fd) => isatty(fd));
  const known = keyboard ? ['SIGINT', 'SIGQUIT', 'SIGBREAK'] : [];
  // Before the start: a signal that comes in the first moment must not end Node alone.
  for (const signal of windows ? ['SIGINT', 'SIGBREAK'] : ['SIGINT', 'SIGQUIT', 'SIGTERM', 'SIGHUP', 'SIGUSR2']) {
    process.on(signal, () => known.includes(signal) || child.kill(signal));
  }
  const child = spawn(program, args, { stdio: 'inherit' });
  child.on('error', (e) => {
    console.error(`${name} did not start. ${e.message}`);
    process.exit(1);
  });
  child.on('exit', (code, signal) => {
    if (!signal) process.exit(code);
    process.removeAllListeners(signal);
    process.kill(process.pid, signal);
  });
}

const program = find();
become(program);
stay(program);

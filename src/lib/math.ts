
export function evaluateMath(raw: string): string {
  const expr = raw
    .replace(/×/g, '*')
    .replace(/÷/g, '/')
    .replace(/,/g, '.')
    .replace(/\*\*/g, '^')
    .trim();

  if (!expr) return '0';

  if (/^[0-9+\-*\/%^()\s]+$/.test(expr)) {
    try {
      return parseBigIntExpr(expr).toString();
    } catch {

    }
  }

  try {
    const val = parseFloatExpr(expr);
    if (Number.isInteger(val) && Math.abs(val) < 9e14) {
      return val.toString();
    }

    const s = val.toFixed(10);
    return s.replace(/\.?0+$/, '');
  } catch (err: any) {
    return `Error: ${err?.message || 'Invalid expression'}`;
  }
}

function parseBigIntExpr(expr: string): bigint {
  const tokens = tokenize(expr);
  let pos = 0;

  function peek(): string | null {
    return pos < tokens.length ? tokens[pos] : null;
  }

  function consume(expected?: string): string {
    const t = tokens[pos++];
    if (expected && t !== expected) {
      throw new Error(`Expected ${expected} but got ${t}`);
    }
    return t;
  }

  function parseAddSub(): bigint {
    let left = parseMul();
    while (peek() === '+' || peek() === '-') {
      const op = consume();
      const right = parseMul();
      if (op === '+') left += right;
      else left -= right;
    }
    return left;
  }

  function parseMul(): bigint {
    let left = parsePower();
    while (peek() === '*' || peek() === '/' || peek() === '%') {
      const op = consume();
      const right = parsePower();
      if (op === '*') {
        left *= right;
      } else if (op === '/') {
        if (right === 0n) throw new Error('Division by zero');
        if (left % right !== 0n) throw new Error('Non-integer division');
        left /= right;
      } else {
        if (right === 0n) throw new Error('Modulo by zero');
        left %= right;
      }
    }
    return left;
  }

  function parsePower(): bigint {
    let left = parsePrimary();
    while (peek() === '^') {
      consume('^');
      const right = parsePrimary();
      left = left ** right;
    }
    return left;
  }

  function parsePrimary(): bigint {
    const t = peek();
    if (t === '-') {
      consume('-');
      return -parsePrimary();
    }
    if (t === '+') {
      consume('+');
      return parsePrimary();
    }
    if (t === '(') {
      consume('(');
      const val = parseAddSub();
      consume(')');
      return val;
    }
    if (t && /^\d+$/.test(t)) {
      return BigInt(consume());
    }
    throw new Error(`Unexpected token: ${t}`);
  }

  const result = parseAddSub();
  if (pos < tokens.length) {
    throw new Error(`Unexpected trailing input: ${tokens.slice(pos).join(' ')}`);
  }
  return result;
}

function parseFloatExpr(expr: string): number {
  const tokens = tokenize(expr);
  let pos = 0;

  function peek(): string | null {
    return pos < tokens.length ? tokens[pos] : null;
  }

  function consume(expected?: string): string {
    const t = tokens[pos++];
    if (expected && t !== expected) {
      throw new Error(`Expected ${expected} but got ${t}`);
    }
    return t;
  }

  function parseAddSub(): number {
    let left = parseMulDiv();
    while (peek() === '+' || peek() === '-') {
      const op = consume();
      const right = parseMulDiv();
      if (op === '+') left += right;
      else left -= right;
    }
    return left;
  }

  function parseMulDiv(): number {
    let left = parsePower();
    while (peek() === '*' || peek() === '/' || peek() === '%') {
      const op = consume();
      const right = parsePower();
      if (op === '*') left *= right;
      else if (op === '/') {
        if (right === 0) throw new Error('Division by zero');
        left /= right;
      } else {
        left %= right;
      }
    }
    return left;
  }

  function parsePower(): number {
    let left = parsePrimary();
    while (peek() === '^') {
      consume('^');
      const right = parsePrimary();
      left = Math.pow(left, right);
    }
    return left;
  }

  function parsePrimary(): number {
    const t = peek();
    if (t === '-') {
      consume('-');
      return -parsePrimary();
    }
    if (t === '+') {
      consume('+');
      return parsePrimary();
    }
    if (t === '(') {
      consume('(');
      const val = parseAddSub();
      consume(')');
      return val;
    }
    if (t && /^\d+(\.\d+)?$/.test(t)) {
      return parseFloat(consume());
    }
    throw new Error(`Unexpected token: ${t}`);
  }

  const result = parseAddSub();
  if (pos < tokens.length) {
    throw new Error(`Unexpected trailing input: ${tokens.slice(pos).join(' ')}`);
  }
  return result;
}

function tokenize(input: string): string[] {
  const tokens: string[] = [];
  let i = 0;
  while (i < input.length) {
    const ch = input[i];
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    if (/\d|\./.test(ch)) {
      let num = '';
      while (i < input.length && /[\d.]/.test(input[i])) {
        num += input[i++];
      }
      tokens.push(num);
      continue;
    }
    if (['+', '-', '*', '/', '%', '^', '(', ')'].includes(ch)) {
      tokens.push(ch);
      i++;
      continue;
    }
    i++;
  }
  return tokens;
}

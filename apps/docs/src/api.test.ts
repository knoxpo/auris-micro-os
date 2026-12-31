import { expect, test } from 'bun:test';
import { methodsOf, parametersOf, partsOf } from '../scripts/api';

test('parameters and results are read from a signature', () => {
  const read = parametersOf("pub fn capture<'b>(\n    &mut self,\n    _cx: &ThreadCx,\n    mut new: impl FnMut(&mut L, bool) -> L,\n) -> Result<&'b [Pulse], Error>");
  expect(read.parameters).toEqual([
    { name: 'cx', type: '&ThreadCx' },
    { name: 'new', type: 'impl FnMut(&mut L, bool) -> L' },
  ]);
  expect(read.returns).toBe("Result<&'b [Pulse], Error>");
  expect(parametersOf('pub fn set(&mut self, on: bool)').returns).toBeUndefined();
});

test('fields and methods lose their comments in the code and keep them beside it', () => {
  const fields = partsOf('pub struct Pulse {\n    /// Whether it was high.\n    pub high: bool,\n}');
  expect(fields).toEqual({ title: 'Fields', parts: [{ name: 'high', type: 'bool', docs: 'Whether it was high.' }], code: 'pub struct Pulse {\n    pub high: bool,\n}' });
  const trait = methodsOf('pub trait Bus {\n    /// Dark.\n    const OFF: u8;\n    /// Starts afresh.\n    fn reset(\n        &mut self,\n    );\n}');
  expect(trait?.methods).toEqual([{ name: 'reset', docs: 'Starts afresh.', code: 'fn reset(\n    &mut self,\n);' }]);
  expect(trait?.code).toBe('pub trait Bus {\n    /// Dark.\n    const OFF: u8;\n    fn reset(\n        &mut self,\n    );\n}');
});

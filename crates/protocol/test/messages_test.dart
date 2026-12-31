// Runs the test messages that auris-schema makes, and damages what no generated test reaches: the
// header of a message and its frames. Run it in `crates/protocol` with `dart test`.

import 'dart:typed_data';

import 'package:test/test.dart';

import '../dart/auris_messages.dart';
import '../dart/auris_messages_test.dart' as auris;
import '../dart/auris_protocol.dart';
import '../tests/everything/messages_test.dart' as everything;
import '../tests/fan/messages_test.dart' as fan;
import '../tests/lamp/messages_test.dart' as lamp;

void main() {
  test('Auris', auris.main);
  test('everything', everything.main);
  test('fan', fan.main);
  test('lamp', lamp.main);

  test('a changed header means a known message, an unknown one, or an error', () {
    final message = Release(scope: 3).toBytes(7);
    for (var at = 0; at < message.length; at += 1) {
      for (var value = 0; value < 256; value += 1) {
        final from = Reader(Uint8List.fromList(message)..[at] = value);
        try {
          readAurisMessage(Header.read(from), from);
        } on ProtocolException {
          // Refused.
        }
      }
    }
    expect(readAurisMessage(const Header(255, 255, 0), Reader(Uint8List(0))), isNull);
  });

  test('a message that is too long is refused before it is stored', () {
    const length = largestMessage + 1;
    final first = Uint8List.fromList([0x80, length & 0xFF, length >> 8, 1]);
    expect(Joiner().add(first), isNull);
    expect(() => frames(Uint8List(100000), 244), throwsA(ProtocolException.tooLarge));
  });

  test('changed and cut frames never make the joiner throw', () {
    final message = Uint8List.fromList(List.generate(100, (at) => at));
    final all = frames(message, 30);
    for (var frame = 0; frame < all.length; frame += 1) {
      for (var at = 0; at < all[frame].length; at += 1) {
        for (var value = 0; value < 256; value += 1) {
          final joiner = Joiner();
          for (var other = 0; other < all.length; other += 1) {
            joiner.add(other == frame ? (Uint8List.fromList(all[other])..[at] = value) : all[other]);
          }
        }
      }
      for (var end = 0; end < all[frame].length; end += 1) {
        Joiner().add(Uint8List.sublistView(all[frame], 0, end));
      }
    }
  });
}

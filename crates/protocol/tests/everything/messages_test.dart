// Made by auris-schema from the schema every_thing 2.3. Change that file, not this one.
//
// Each message as bytes that auris-schema made without this code, cut at every length, changed at
// every byte, and with values that are not allowed. Run it with `dart run --enable-asserts`. It needs no package.

import 'dart:typed_data';

import '../../dart/auris_protocol.dart';
import 'messages.dart';

const number = 263;

typedef Read = Message Function(Reader from);

var checks = 0;

void expect(bool right, String text) {
  checks += 1;
  if (!right) throw StateError(text);
}

Uint8List bytes(String hex) => Uint8List.fromList([
      for (var at = 0; at < hex.length; at += 2)
        int.parse(hex.substring(at, at + 2), radix: 16),
    ]);

String hexOf(Uint8List bytes) => [
      for (final byte in bytes) byte.toRadixString(16).padLeft(2, '0'),
    ].join().toUpperCase();

/// The bytes after the header, as a message and as bytes again.
String again(Uint8List bytes, Read read) =>
    hexOf(read(Reader(Uint8List.sublistView(bytes, headerLength))).toBytes(number));

/// The message has exactly these bytes.
void good(Message message, String hex, Read read) {
  expect(hexOf(message.toBytes(number)) == hex, '$message is not $hex');
  other(message, hex, read);
}

/// These bytes are from another version, and mean this message.
void other(Message message, String hex, Read read) {
  expect(again(bytes(hex), read) == hexOf(message.toBytes(number)), hex);
}

/// What is wrong with these bytes, or null.
ProtocolException? wrong(Uint8List bytes, Read read) {
  try {
    again(bytes, read);
    return null;
  } on ProtocolException catch (wrong) {
    return wrong;
  }
}

/// Every other value of every byte is refused, or is a message that can be written again.
void changed(String hex, Read read) {
  for (var at = headerLength; at < hex.length ~/ 2; at += 1) {
    for (var value = 0; value < 256; value += 1) {
      final other = bytes(hex)..[at] = value;
      final Message message;
      try {
        message = read(Reader(Uint8List.sublistView(other, headerLength)));
      } on ProtocolException {
        continue;
      }
      message.toBytes(number);
    }
  }
  checks += 1;
}

/// Every shorter length is wrong, except these.
void cut(String hex, List<int> ends, Read read) {
  for (var end = headerLength; end < hex.length ~/ 2; end += 1) {
    final found = wrong(Uint8List.sublistView(bytes(hex), 0, end), read);
    final right = ends.contains(end) ? null : ProtocolException.malformed;
    expect(found == right, '$hex up to $end');
  }
  changed(hex, read);
}

void limit(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.outOfRange, hex);
}

void malformed(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.malformed, hex);
}

void main() {
  // An item of bytes that is no byte is not cut to one.
  for (final item in [-1, 256]) {
    ProtocolException? found;
    try {
      Writer().bytes([0, item]);
    } on ProtocolException catch (wrong) {
      found = wrong;
    }
    expect(found == ProtocolException.outOfRange, 'the byte $item');
  }
  good(Numbers(on: true, a: 18, b: 4660, c: 305419896, d: 5, e: 4660, f: -7, side: Side.right), '400107010112341278563412053412F9FFFFFF01', Numbers.read);
  other(Numbers(on: true, a: 18, b: 4660, c: 305419896, d: 5, e: 4660, f: -7, side: Side.right), '400107010112341278563412053412F9FFFFFF01FF', Numbers.read);
  cut('400107010112341278563412053412F9FFFFFF01', [], Numbers.read);
  malformed('400107010212341278563412053412F9FFFFFF01', Numbers.read);
  limit('400107010104341278563412053412F9FFFFFF01', Numbers.read);
  limit('4001070101122B0178563412053412F9FFFFFF01', Numbers.read);
  limit('400107010112419C78563412053412F9FFFFFF01', Numbers.read);
  limit('400107010112341201286BEE053412F9FFFFFF01', Numbers.read);
  limit('400107010112341278563412FA3412F9FFFFFF01', Numbers.read);
  limit('400107010112341278563412063412F9FFFFFF01', Numbers.read);
  limit('40010701011234127856341205D3FEF9FFFFFF01', Numbers.read);
  limit('400107010112341278563412053412FAFFFFFF01', Numbers.read);
  good(Numbers(on: false, a: 5, b: 300, c: 0, d: -5, e: -300, f: -2147483648, side: Side.left), '4001070100052C0100000000FBD4FE0000008000', Numbers.read);
  good(Numbers(on: true, a: 255, b: 40000, c: 4000000000, d: 5, e: 32767, f: -7, side: Side.right), '4001070101FF409C00286BEE05FF7FF9FFFFFF01', Numbers.read);
  good(NumbersReply(sum: 305419896, note: '\u{FEFF}'), '408107017856341203EFBBBF', NumbersReply.read);
  other(NumbersReply(sum: 305419896, note: '\u{FEFF}'), '408107017856341203EFBBBFFF', NumbersReply.read);
  cut('408107017856341203EFBBBF', [], NumbersReply.read);
  malformed('408107017856341201FF', NumbersReply.read);
  limit('408107017856341206616161616161', NumbersReply.read);
  good(NumbersReply(sum: -2147483648, note: ''), '408107010000008000', NumbersReply.read);
  good(NumbersReply(sum: 2147483647, note: 'üüa'), '40810701FFFFFF7F05C3BCC3BC61', NumbersReply.read);
  good(Texts(title: '\u{FEFF}\$\'"\\', data: [1, 2, 3, 4, 5]), '4002070107EFBBBF2427225C05000102030405', Texts.read);
  other(Texts(title: '\u{FEFF}\$\'"\\', data: [1, 2, 3, 4, 5]), '4002070107EFBBBF2427225C05000102030405FF', Texts.read);
  cut('4002070107EFBBBF2427225C05000102030405', [], Texts.read);
  malformed('4002070101FF05000102030405', Texts.read);
  limit('4002070129616161616161616161616161616161616161616161616161616161616161616161616161616161616105000102030405', Texts.read);
  limit('4002070107EFBBBF2427225C41000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000', Texts.read);
  good(Texts(title: '', data: []), '40020701000000', Texts.read);
  good(Texts(title: 'üüüüüüüüüüüüüüüüüüüü', data: [171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171]), '4002070128C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC4000ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB', Texts.read);
  good(TextsReply(), '40820701', TextsReply.read);
  other(TextsReply(), '40820701FF', TextsReply.read);
  cut('40820701', [], TextsReply.read);
  good(Lists(flags: [false, true, true], colours: [Colour.green, Colour.darkBlue], levels: [-100, 100, 100], one: [0]), '407E070100010101FF9CFF6400640000000000', Lists.read);
  other(Lists(flags: [false, true, true], colours: [Colour.green, Colour.darkBlue], levels: [-100, 100, 100], one: [0]), '407E070100010101FF9CFF6400640000000000FF', Lists.read);
  cut('407E070100010101FF9CFF6400640000000000', [], Lists.read);
  malformed('407E070101010201FF9CFF6400640000000000', Lists.read);
  limit('407E070100010101FF640064009BFF00000000', Lists.read);
  limit('407E070100010101FF64006400650000000000', Lists.read);
  good(Lists(flags: [false, false, false], colours: [Colour.green, Colour.green], levels: [-100, -100, -100], one: [0]), '407E070100000001019CFF9CFF9CFF00000000', Lists.read);
  good(Lists(flags: [true, true, true], colours: [Colour.darkBlue, Colour.darkBlue], levels: [100, 100, 100], one: [4294967295]), '407E0701010101FFFF640064006400FFFFFFFF', Lists.read);
  good(ListsReply(), '40FE0701', ListsReply.read);
  other(ListsReply(), '40FE0701FF', ListsReply.read);
  cut('40FE0701', [], ListsReply.read);
  good(Grown(first: 18, second: 4660, third: Colour.darkBlue, fourth: '\u{FEFF}\$\'"\\', fifth: [1, 2, 3, 4], sixth: [-128, 18], seventh: true), '40030701123412FF07EFBBBF2427225C040001020304801201', Grown.read);
  other(Grown(first: 18, second: 4660, third: Colour.darkBlue, fourth: '\u{FEFF}\$\'"\\', fifth: [1, 2, 3, 4], sixth: [-128, 18], seventh: true), '40030701123412FF07EFBBBF2427225C040001020304801201FF', Grown.read);
  other(Grown(first: 18, second: 500, third: Colour.darkBlue, fourth: 'it\'s \$5', fifth: [], sixth: [-1, -1], seventh: true), '4003070112', Grown.read);
  other(Grown(first: 18, second: 4660, third: Colour.darkBlue, fourth: 'it\'s \$5', fifth: [], sixth: [-1, -1], seventh: true), '40030701123412FF', Grown.read);
  other(Grown(first: 18, second: 4660, third: Colour.darkBlue, fourth: '\u{FEFF}\$\'"\\', fifth: [], sixth: [-1, -1], seventh: true), '40030701123412FF07EFBBBF2427225C', Grown.read);
  cut('40030701123412FF07EFBBBF2427225C040001020304801201', [5, 8, 16], Grown.read);
  limit('40030701120000FF07EFBBBF2427225C040001020304801201', Grown.read);
  malformed('40030701123412FF01FF040001020304801201', Grown.read);
  limit('40030701123412FF15616161616161616161616161616161616161616161040001020304801201', Grown.read);
  limit('40030701123412FF07EFBBBF2427225C05000000000000801201', Grown.read);
  malformed('40030701123412FF07EFBBBF2427225C040001020304801202', Grown.read);
  good(Grown(first: 0, second: 1, third: Colour.green, fourth: '', fifth: [], sixth: [-128, -128], seventh: false), '4003070100010001000000808000', Grown.read);
  good(Grown(first: 255, second: 65535, third: Colour.darkBlue, fourth: 'üüüüüüüüüü', fifth: [171, 171, 171, 171], sixth: [127, 127], seventh: true), '40030701FFFFFFFF14C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC0400ABABABAB7F7F01', Grown.read);
  good(GrownReply(), '40830701', GrownReply.read);
  other(GrownReply(), '40830701FF', GrownReply.read);
  cut('40830701', [], GrownReply.read);
  good(OnlyNew(level: 18), '4004070112', OnlyNew.read);
  other(OnlyNew(level: 18), '4004070112FF', OnlyNew.read);
  other(OnlyNew(level: 7), '40040701', OnlyNew.read);
  cut('4004070112', [4], OnlyNew.read);
  good(OnlyNew(level: 0), '4004070100', OnlyNew.read);
  good(OnlyNew(level: 255), '40040701FF', OnlyNew.read);
  good(OnlyNewReply(), '40840701', OnlyNewReply.read);
  other(OnlyNewReply(), '40840701FF', OnlyNewReply.read);
  cut('40840701', [], OnlyNewReply.read);
  good(Nothing(), '40050701', Nothing.read);
  other(Nothing(), '40050701FF', Nothing.read);
  cut('40050701', [], Nothing.read);
  good(NothingReply(), '40850701', NothingReply.read);
  other(NothingReply(), '40850701FF', NothingReply.read);
  cut('40850701', [], NothingReply.read);
  good(Place(revision: 2147483690, at: [-2147483648, 305419896], label: '\u{FEFF}\$\'"', moving: true), '418107012A000080000000807856341206EFBBBF24272201', Place.read);
  other(Place(revision: 2147483690, at: [-2147483648, 305419896], label: '\u{FEFF}\$\'"', moving: true), '418107012A000080000000807856341206EFBBBF24272201FF', Place.read);
  other(Place(revision: 2147483690, at: [-2147483648, 305419896], label: '\u{FEFF}\$\'"', moving: false), '418107012A000080000000807856341206EFBBBF242722', Place.read);
  cut('418107012A000080000000807856341206EFBBBF24272201', [23], Place.read);
  malformed('418107012A000080000000807856341201FF01', Place.read);
  limit('418107012A00008000000080785634120D6161616161616161616161616101', Place.read);
  malformed('418107012A000080000000807856341206EFBBBF24272202', Place.read);
  good(Place(revision: 2147483690, at: [-2147483648, -2147483648], label: '', moving: false), '418107012A00008000000080000000800000', Place.read);
  good(Place(revision: 2147483690, at: [2147483647, 2147483647], label: 'üüüüüü', moving: true), '418107012A000080FFFFFF7FFFFFFF7F0CC3BCC3BCC3BCC3BCC3BCC3BC01', Place.read);
  good(Empty(revision: 2147483690), '41FE07012A000080', Empty.read);
  other(Empty(revision: 2147483690), '41FE07012A000080FF', Empty.read);
  cut('41FE07012A000080', [], Empty.read);
  good(Motor(count: 65534, atMs: 4026591840, current: 305419896), '42870701FEFF60EA00F078563412', Motor.read);
  other(Motor(count: 65534, atMs: 4026591840, current: 305419896), '42870701FEFF60EA00F078563412FF', Motor.read);
  cut('42870701FEFF60EA00F078563412', [], Motor.read);
  good(Motor(count: 65534, atMs: 4026591840, current: -2147483648), '42870701FEFF60EA00F000000080', Motor.read);
  good(Motor(count: 65534, atMs: 4026591840, current: 2147483647), '42870701FEFF60EA00F0FFFFFF7F', Motor.read);
  good(Debug(count: 65534, atMs: 4026591840, utf8: '\u{FEFF}\$\'', wrong: Wrong.same), '42880701FEFF60EA00F005EFBBBF242701', Debug.read);
  other(Debug(count: 65534, atMs: 4026591840, utf8: '\u{FEFF}\$\'', wrong: Wrong.same), '42880701FEFF60EA00F005EFBBBF242701FF', Debug.read);
  cut('42880701FEFF60EA00F005EFBBBF242701', [], Debug.read);
  malformed('42880701FEFF60EA00F001FF01', Debug.read);
  limit('42880701FEFF60EA00F00A6161616161616161616101', Debug.read);
  good(Debug(count: 65534, atMs: 4026591840, utf8: '', wrong: Wrong.other), '42880701FEFF60EA00F00000', Debug.read);
  good(Debug(count: 65534, atMs: 4026591840, utf8: 'üüüüa', wrong: Wrong.same), '42880701FEFF60EA00F009C3BCC3BCC3BCC3BC6101', Debug.read);
  print('$checks checks passed');
}

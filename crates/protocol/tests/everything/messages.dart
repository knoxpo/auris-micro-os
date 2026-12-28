// Made by auris-schema from the schema every_thing 2.3. Change that file, not this one.

import 'dart:convert' as $convert;

import '../../dart/auris_protocol.dart';

/// The major and the minor version of the schema.
const everyThingVersion = [2, 3];

/// The scope of the lease `motor`.
const motorLease = 9;

/// The scope of the lease `horn`.
const hornLease = 0;

/// A newer device may send a value that is not known here.
class Colour {
  const Colour(this.value);

  static const red = Colour(3);
  static const green = Colour(1);
  static const darkBlue = Colour(255);

  static const values = [red, green, darkBlue];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Colour && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        3 => 'red',
        1 => 'green',
        255 => 'darkBlue',
        _ => 'unknown value $value',
      };
}

/// A newer device may send a value that is not known here.
class Side {
  const Side(this.value);

  static const left = Side(0);
  static const right = Side(1);

  static const values = [left, right];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Side && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        0 => 'left',
        1 => 'right',
        _ => 'unknown value $value',
      };
}

/// A newer device may send a value that is not known here.
class Wrong {
  const Wrong(this.value);

  static const other = Wrong(0);
  static const same = Wrong(1);

  static const values = [other, same];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Wrong && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        0 => 'other',
        1 => 'same',
        _ => 'unknown value $value',
      };
}

/// A newer device may send a value that is not known here.
class EveryThingReason {
  const EveryThingReason(this.value);

  static const tooHot = EveryThingReason(128);
  static const lidOpen = EveryThingReason(200);

  static const values = [tooHot, lidOpen];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is EveryThingReason && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        128 => 'tooHot',
        200 => 'lidOpen',
        _ => 'unknown value $value',
      };
}

class Numbers extends Message {
  const Numbers({required this.on, required this.a, required this.b, required this.c, required this.d, required this.e, required this.f, required this.side});

  factory Numbers.read(Reader $from) {
    final on = $from.flag();
    final a = $from.u8();
    final b = $from.u16();
    final c = $from.u32();
    final d = $from.i8();
    final e = $from.i16();
    final f = $from.i32();
    final side = Side($from.u8());
    final $message = Numbers(on: on, a: a, b: b, c: c, d: d, e: e, f: f, side: side);
    $message.check();
    return $message;
  }

  final bool on;

  /// At least 5.
  final int a;

  /// From 300 to 40000.
  final int b;

  /// At most 4000000000.
  final int c;

  /// From -5 to 5.
  final int d;

  /// At least -300.
  final int e;

  /// At most -7.
  final int f;

  final Side side;

  static const groupId = 64;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => NumbersReply.kindId;

  @override
  bool get isKept => a >= 5 && b >= 300 && b <= 40000 && c <= 4000000000 && d >= -5 && d <= 5 && e >= -300 && f <= -7;

  @override
  void writeTo(Writer $to) {
    $to.flag(on);
    $to.u8(a);
    $to.u16(b);
    $to.u32(c);
    $to.i8(d);
    $to.i16(e);
    $to.i32(f);
    $to.u8(side.value);
  }
}

class NumbersReply extends Message {
  const NumbersReply({required this.sum, required this.note});

  factory NumbersReply.read(Reader $from) {
    final sum = $from.i32();
    final note = $from.text();
    final $message = NumbersReply(sum: sum, note: note);
    $message.check();
    return $message;
  }

  /// In mm.
  final int sum;

  /// At most 5 bytes.
  final String note;

  static const groupId = 64;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => $convert.utf8.encode(note).length <= 5;

  @override
  void writeTo(Writer $to) {
    $to.i32(sum);
    $to.text(note);
  }
}

class Texts extends Message {
  const Texts({required this.title, required this.data});

  factory Texts.read(Reader $from) {
    final title = $from.text();
    final data = $from.bytes();
    final $message = Texts(title: title, data: data);
    $message.check();
    return $message;
  }

  /// At most 40 bytes.
  final String title;

  /// At most 64 bytes.
  final List<int> data;

  static const groupId = 64;
  static const kindId = 2;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => TextsReply.kindId;

  @override
  bool get isKept => $convert.utf8.encode(title).length <= 40 && data.length <= 64;

  @override
  void writeTo(Writer $to) {
    $to.text(title);
    $to.bytes(data);
  }
}

class TextsReply extends Message {
  const TextsReply();

  factory TextsReply.read(Reader $from) {
    final $message = const TextsReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 130;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Lists extends Message {
  const Lists({required this.flags, required this.colours, required this.levels, required this.one});

  factory Lists.read(Reader $from) {
    final flags = [for (var $at = 0; $at < 3; $at += 1) $from.flag()];
    final colours = [for (var $at = 0; $at < 2; $at += 1) Colour($from.u8())];
    final levels = [for (var $at = 0; $at < 3; $at += 1) $from.i16()];
    final one = [for (var $at = 0; $at < 1; $at += 1) $from.u32()];
    final $message = Lists(flags: flags, colours: colours, levels: levels, one: one);
    $message.check();
    return $message;
  }

  final List<bool> flags;

  final List<Colour> colours;

  /// From -100 to 100.
  final List<int> levels;

  final List<int> one;

  static const groupId = 64;
  static const kindId = 126;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => ListsReply.kindId;

  @override
  bool get mayRepeat => true;

  @override
  bool get isKept => flags.length == 3 && colours.length == 2 && levels.length == 3 && levels.every(($item) => $item >= -100 && $item <= 100) && one.length == 1;

  @override
  void writeTo(Writer $to) {
    for (final $item in flags) {
      $to.flag($item);
    }
    for (final $item in colours) {
      $to.u8($item.value);
    }
    for (final $item in levels) {
      $to.i16($item);
    }
    for (final $item in one) {
      $to.u32($item);
    }
  }
}

class ListsReply extends Message {
  const ListsReply();

  factory ListsReply.read(Reader $from) {
    final $message = const ListsReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 254;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Grown extends Message {
  const Grown({required this.first, this.second = 500, this.third = Colour.darkBlue, this.fourth = 'it\'s \$5', this.fifth = const [], this.sixth = const [-1, -1], this.seventh = true});

  factory Grown.read(Reader $from) {
    final first = $from.u8();
    int second = 500;
    Colour third = Colour.darkBlue;
    String fourth = 'it\'s \$5';
    List<int> fifth = const [];
    List<int> sixth = const [-1, -1];
    bool seventh = true;
    if (!$from.isEmpty) {
      second = $from.u16();
      third = Colour($from.u8());
    }
    if (!$from.isEmpty) {
      fourth = $from.text();
    }
    if (!$from.isEmpty) {
      fifth = $from.bytes();
      sixth = [for (var $at = 0; $at < 2; $at += 1) $from.i8()];
      seventh = $from.flag();
    }
    final $message = Grown(first: first, second: second, third: third, fourth: fourth, fifth: fifth, sixth: sixth, seventh: seventh);
    $message.check();
    return $message;
  }

  final int first;

  /// At least 1. Since version 2.1.
  final int second;

  /// Since version 2.1.
  final Colour third;

  /// At most 20 bytes. Since version 2.2.
  final String fourth;

  /// At most 4 bytes. Since version 2.3.
  final List<int> fifth;

  /// Since version 2.3.
  final List<int> sixth;

  /// Since version 2.3.
  final bool seventh;

  static const groupId = 64;
  static const kindId = 3;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => GrownReply.kindId;

  @override
  bool get isKept => second >= 1 && $convert.utf8.encode(fourth).length <= 20 && fifth.length <= 4 && sixth.length == 2;

  @override
  void writeTo(Writer $to) {
    $to.u8(first);
    $to.u16(second);
    $to.u8(third.value);
    $to.text(fourth);
    $to.bytes(fifth);
    for (final $item in sixth) {
      $to.i8($item);
    }
    $to.flag(seventh);
  }
}

class GrownReply extends Message {
  const GrownReply();

  factory GrownReply.read(Reader $from) {
    final $message = const GrownReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 131;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class OnlyNew extends Message {
  const OnlyNew({this.level = 7});

  factory OnlyNew.read(Reader $from) {
    int level = 7;
    if (!$from.isEmpty) {
      level = $from.u8();
    }
    final $message = OnlyNew(level: level);
    $message.check();
    return $message;
  }

  /// Since version 2.2.
  final int level;

  static const groupId = 64;
  static const kindId = 4;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => OnlyNewReply.kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(level);
  }
}

class OnlyNewReply extends Message {
  const OnlyNewReply();

  factory OnlyNewReply.read(Reader $from) {
    final $message = const OnlyNewReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 132;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Nothing extends Message {
  const Nothing();

  factory Nothing.read(Reader $from) {
    final $message = const Nothing();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 5;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => NothingReply.kindId;

  @override
  void writeTo(Writer $to) {}
}

class NothingReply extends Message {
  const NothingReply();

  factory NothingReply.read(Reader $from) {
    final $message = const NothingReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 133;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Place extends StateRecord {
  const Place({required this.revision, required this.at, required this.label, this.moving = false});

  factory Place.read(Reader $from) {
    final revision = $from.u32();
    final at = [for (var $at = 0; $at < 2; $at += 1) $from.i32()];
    final label = $from.text();
    bool moving = false;
    if (!$from.isEmpty) {
      moving = $from.flag();
    }
    final $message = Place(revision: revision, at: at, label: label, moving: moving);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  /// In mm.
  final List<int> at;

  /// At most 12 bytes.
  final String label;

  /// Since version 2.3.
  final bool moving;

  static const groupId = 65;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => at.length == 2 && $convert.utf8.encode(label).length <= 12;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    for (final $item in at) {
      $to.i32($item);
    }
    $to.text(label);
    $to.flag(moving);
  }
}

class Empty extends StateRecord {
  const Empty({required this.revision});

  factory Empty.read(Reader $from) {
    final revision = $from.u32();
    final $message = Empty(revision: revision);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  static const groupId = 65;
  static const kindId = 254;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
  }
}

class Motor extends Message {
  const Motor({required this.count, required this.atMs, required this.current});

  factory Motor.read(Reader $from) {
    final count = $from.u16();
    final atMs = $from.u32();
    final current = $from.i32();
    final $message = Motor(count: count, atMs: atMs, current: current);
    $message.check();
    return $message;
  }

  final int count;

  final int atMs;

  /// In mA.
  final int current;

  static const groupId = 66;
  static const kindId = 135;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u16(count);
    $to.u32(atMs);
    $to.i32(current);
  }
}

class Debug extends Message {
  const Debug({required this.count, required this.atMs, required this.utf8, required this.wrong});

  factory Debug.read(Reader $from) {
    final count = $from.u16();
    final atMs = $from.u32();
    final utf8 = $from.text();
    final wrong = Wrong($from.u8());
    final $message = Debug(count: count, atMs: atMs, utf8: utf8, wrong: wrong);
    $message.check();
    return $message;
  }

  final int count;

  final int atMs;

  /// At most 9 bytes.
  final String utf8;

  final Wrong wrong;

  static const groupId = 66;
  static const kindId = 136;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => $convert.utf8.encode(utf8).length <= 9;

  @override
  void writeTo(Writer $to) {
    $to.u16(count);
    $to.u32(atMs);
    $to.text(utf8);
    $to.u8(wrong.value);
  }
}

/// One function for each request. It ends with the reply, or throws [RequestRefused] or [NoAnswer].
class EveryThingCommands {
  const EveryThingCommands(this._client);

  final Client _client;

  /// Needs the role `user`. Never send it again without looking at the state first.
  Future<NumbersReply> numbers({required bool on, required int a, required int b, required int c, required int d, required int e, required int f, required Side side}) async =>
      NumbersReply.read(await _client.request(Numbers(on: on, a: a, b: b, c: c, d: d, e: e, f: f, side: side)));

  /// Needs the role `owner`, and the lease `motor`. Never send it again without looking at the state first.
  Future<TextsReply> texts({required String title, required List<int> data}) async =>
      TextsReply.read(await _client.request(Texts(title: title, data: data)));

  /// Needs the role `user`, and the lease `horn`. Doing it twice is the same as once. Since version 2.1.
  Future<ListsReply> lists({required List<bool> flags, required List<Colour> colours, required List<int> levels, required List<int> one}) async =>
      ListsReply.read(await _client.request(Lists(flags: flags, colours: colours, levels: levels, one: one)));

  /// Needs the role `user`. Never send it again without looking at the state first.
  Future<GrownReply> grown({required int first, int second = 500, Colour third = Colour.darkBlue, String fourth = 'it\'s \$5', List<int> fifth = const [], List<int> sixth = const [-1, -1], bool seventh = true}) async =>
      GrownReply.read(await _client.request(Grown(first: first, second: second, third: third, fourth: fourth, fifth: fifth, sixth: sixth, seventh: seventh)));

  /// Needs the role `user`. Never send it again without looking at the state first.
  Future<OnlyNewReply> onlyNew({int level = 7}) async =>
      OnlyNewReply.read(await _client.request(OnlyNew(level: level)));

  /// Needs the role `owner`. Never send it again without looking at the state first.
  Future<NothingReply> nothing() async =>
      NothingReply.read(await _client.request(const Nothing()));
}

/// A message of the device, or null if it is from a newer version and not known here.
Message? readEveryThingMessage(Header header, Reader fields) =>
    switch ((header.group, header.kind)) {
      (NumbersReply.groupId, NumbersReply.kindId) => NumbersReply.read(fields),
      (TextsReply.groupId, TextsReply.kindId) => TextsReply.read(fields),
      (ListsReply.groupId, ListsReply.kindId) => ListsReply.read(fields),
      (GrownReply.groupId, GrownReply.kindId) => GrownReply.read(fields),
      (OnlyNewReply.groupId, OnlyNewReply.kindId) => OnlyNewReply.read(fields),
      (NothingReply.groupId, NothingReply.kindId) => NothingReply.read(fields),
      (Place.groupId, Place.kindId) => Place.read(fields),
      (Empty.groupId, Empty.kindId) => Empty.read(fields),
      (Motor.groupId, Motor.kindId) => Motor.read(fields),
      (Debug.groupId, Debug.kindId) => Debug.read(fields),
      _ => null,
    };

// Made by auris-schema from the schema fan 1.0. Change that file, not this one.

import 'dart:convert' as $convert;

import '../../dart/auris_protocol.dart';

/// The major and the minor version of the schema.
const fanVersion = [1, 0];

/// The scope of the lease `motor`.
const motorLease = 1;

/// The scope of the lease `lamp`.
const lampLease = 4;

class SetSpeed extends Message {
  const SetSpeed({required this.level});

  factory SetSpeed.read(Reader $from) {
    final level = $from.u8();
    final $message = SetSpeed(level: level);
    $message.check();
    return $message;
  }

  /// In %. At most 100.
  final int level;

  static const groupId = 64;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => SetSpeedReply.kindId;

  @override
  bool get mayRepeat => true;

  @override
  bool get isKept => level <= 100;

  @override
  void writeTo(Writer $to) {
    $to.u8(level);
  }
}

class SetSpeedReply extends Message {
  const SetSpeedReply();

  factory SetSpeedReply.read(Reader $from) {
    final $message = const SetSpeedReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Faster extends Message {
  const Faster({required this.steps});

  factory Faster.read(Reader $from) {
    final steps = $from.u8();
    final $message = Faster(steps: steps);
    $message.check();
    return $message;
  }

  /// At most 10.
  final int steps;

  static const groupId = 64;
  static const kindId = 2;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => FasterReply.kindId;

  @override
  bool get isKept => steps <= 10;

  @override
  void writeTo(Writer $to) {
    $to.u8(steps);
  }
}

class FasterReply extends Message {
  const FasterReply();

  factory FasterReply.read(Reader $from) {
    final $message = const FasterReply();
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

class Rename extends Message {
  const Rename({required this.title});

  factory Rename.read(Reader $from) {
    final title = $from.text();
    final $message = Rename(title: title);
    $message.check();
    return $message;
  }

  /// At most 40 bytes.
  final String title;

  static const groupId = 64;
  static const kindId = 3;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => RenameReply.kindId;

  @override
  bool get mayRepeat => true;

  @override
  bool get isKept => $convert.utf8.encode(title).length <= 40;

  @override
  void writeTo(Writer $to) {
    $to.text(title);
  }
}

class RenameReply extends Message {
  const RenameReply();

  factory RenameReply.read(Reader $from) {
    final $message = const RenameReply();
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

class Speed extends StateRecord {
  const Speed({required this.revision, required this.level});

  factory Speed.read(Reader $from) {
    final revision = $from.u32();
    final level = $from.u8();
    final $message = Speed(revision: revision, level: level);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  /// In %.
  final int level;

  static const groupId = 65;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    $to.u8(level);
  }
}

class Title extends StateRecord {
  const Title({required this.revision, required this.title});

  factory Title.read(Reader $from) {
    final revision = $from.u32();
    final title = $from.text();
    final $message = Title(revision: revision, title: title);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  /// At most 40 bytes.
  final String title;

  static const groupId = 65;
  static const kindId = 130;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => $convert.utf8.encode(title).length <= 40;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    $to.text(title);
  }
}

class Hours extends StateRecord {
  const Hours({required this.revision, required this.hours});

  factory Hours.read(Reader $from) {
    final revision = $from.u32();
    final hours = $from.u32();
    final $message = Hours(revision: revision, hours: hours);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  /// In h.
  final int hours;

  static const groupId = 65;
  static const kindId = 133;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    $to.u32(hours);
  }
}

class Blocked extends StateRecord {
  const Blocked({required this.revision});

  factory Blocked.read(Reader $from) {
    final revision = $from.u32();
    final $message = Blocked(revision: revision);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  static const groupId = 65;
  static const kindId = 134;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
  }
}

class Air extends StateRecord {
  const Air({required this.revision, required this.inside, required this.outside});

  factory Air.read(Reader $from) {
    final revision = $from.u32();
    final inside = $from.i16();
    final outside = $from.i16();
    final $message = Air(revision: revision, inside: inside, outside: outside);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  /// In 0.1 C.
  final int inside;

  /// In 0.1 C.
  final int outside;

  static const groupId = 65;
  static const kindId = 135;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    $to.i16(inside);
    $to.i16(outside);
  }
}

class Current extends Message {
  const Current({required this.count, required this.atMs, required this.current});

  factory Current.read(Reader $from) {
    final count = $from.u16();
    final atMs = $from.u32();
    final current = $from.u16();
    final $message = Current(count: count, atMs: atMs, current: current);
    $message.check();
    return $message;
  }

  final int count;

  final int atMs;

  /// In mA.
  final int current;

  static const groupId = 66;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u16(count);
    $to.u32(atMs);
    $to.u16(current);
  }
}

class Noise extends Message {
  const Noise({required this.count, required this.atMs, required this.levels});

  factory Noise.read(Reader $from) {
    final count = $from.u16();
    final atMs = $from.u32();
    final levels = [for (var $at = 0; $at < 4; $at += 1) $from.u8()];
    final $message = Noise(count: count, atMs: atMs, levels: levels);
    $message.check();
    return $message;
  }

  final int count;

  final int atMs;

  /// In dB.
  final List<int> levels;

  static const groupId = 66;
  static const kindId = 130;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => levels.length == 4;

  @override
  void writeTo(Writer $to) {
    $to.u16(count);
    $to.u32(atMs);
    for (final $item in levels) {
      $to.u8($item);
    }
  }
}

/// One function for each request. It ends with the reply, or throws [RequestRefused] or [NoAnswer].
class FanCommands {
  const FanCommands(this._client);

  final Client _client;

  /// Needs the role `user`, and the lease `motor`. Doing it twice is the same as once.
  Future<SetSpeedReply> setSpeed({required int level}) async =>
      SetSpeedReply.read(await _client.request(SetSpeed(level: level)));

  /// Needs the role `user`, and the lease `motor`. Never send it again without looking at the state first.
  Future<FasterReply> faster({required int steps}) async =>
      FasterReply.read(await _client.request(Faster(steps: steps)));

  /// Needs the role `user`. Doing it twice is the same as once.
  Future<RenameReply> rename({required String title}) async =>
      RenameReply.read(await _client.request(Rename(title: title)));
}

/// A message of the device, or null if it is from a newer version and not known here.
Message? readFanMessage(Header header, Reader fields) =>
    switch ((header.group, header.kind)) {
      (SetSpeedReply.groupId, SetSpeedReply.kindId) => SetSpeedReply.read(fields),
      (FasterReply.groupId, FasterReply.kindId) => FasterReply.read(fields),
      (RenameReply.groupId, RenameReply.kindId) => RenameReply.read(fields),
      (Speed.groupId, Speed.kindId) => Speed.read(fields),
      (Title.groupId, Title.kindId) => Title.read(fields),
      (Hours.groupId, Hours.kindId) => Hours.read(fields),
      (Blocked.groupId, Blocked.kindId) => Blocked.read(fields),
      (Air.groupId, Air.kindId) => Air.read(fields),
      (Current.groupId, Current.kindId) => Current.read(fields),
      (Noise.groupId, Noise.kindId) => Noise.read(fields),
      _ => null,
    };

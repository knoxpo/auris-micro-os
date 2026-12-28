/// The Auris Device Protocol for an app. The messages come from a schema, with auris-schema.
///
/// It needs only the libraries of Dart itself, and knows no Bluetooth: the app brings what it
/// received to [Joiner], and sends what [frames] makes.
///
/// Dart was not installed when this was written, so nobody has compiled it yet.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'auris_messages.dart';

/// The bytes before the fields.
const headerLength = 4;

/// The largest message that this side takes and sends.
const largestMessage = 512;

/// Bytes that are no message, or a message that breaks a limit of its schema.
class ProtocolException implements Exception {
  const ProtocolException._(this._text);

  /// A wrong length, or bytes that the type does not have.
  static const malformed = ProtocolException._('malformed message');

  /// A value outside of its limits.
  static const outOfRange = ProtocolException._('value outside of its limits');

  /// Longer than the other side takes.
  static const tooLarge = ProtocolException._('message too large');

  final String _text;

  @override
  String toString() => _text;
}

/// The device said no.
class RequestRefused implements Exception {
  const RequestRefused(this.reason, this.waitMs);

  /// A `Reason` of Auris, or one of the product from 128 up.
  final int reason;

  /// When to try again, in milliseconds. 0 means that time alone does not help.
  final int waitMs;

  @override
  String toString() => 'refused with reason $reason';
}

/// No reply came, so it is not known whether the device did it. Look at the state, and do not say that
/// it failed.
class NoAnswer implements Exception {
  const NoAnswer();

  @override
  String toString() => 'no answer';
}

/// Reads the fields of a message.
class Reader {
  Reader(Uint8List bytes)
      : _bytes = bytes,
        _data = ByteData.sublistView(bytes);

  final Uint8List _bytes;
  final ByteData _data;
  int _at = 0;

  bool get isEmpty => _at == _bytes.length;

  /// Where the next bytes begin.
  int _take(int length) {
    final start = _at;
    if (_bytes.length - start < length) throw ProtocolException.malformed;
    _at = start + length;
    return start;
  }

  int u8() => _data.getUint8(_take(1));
  int u16() => _data.getUint16(_take(2), Endian.little);
  int u32() => _data.getUint32(_take(4), Endian.little);
  int i8() => _data.getInt8(_take(1));
  int i16() => _data.getInt16(_take(2), Endian.little);
  int i32() => _data.getInt32(_take(4), Endian.little);

  bool flag() {
    final value = u8();
    if (value > 1) throw ProtocolException.malformed;
    return value == 1;
  }

  Uint8List _part(int length) {
    final start = _take(length);
    return Uint8List.sublistView(_bytes, start, start + length);
  }

  List<int> bytes() => _part(u16());

  String text() {
    final part = _part(u8());
    // Dart leaves out a byte order mark at the start, which belongs to the text here.
    var marks = 0;
    var start = 0;
    while (part.length - start >= 3 &&
        part[start] == 0xEF &&
        part[start + 1] == 0xBB &&
        part[start + 2] == 0xBF) {
      marks += 1;
      start += 3;
    }
    try {
      return '\u{FEFF}' * marks + utf8.decode(Uint8List.sublistView(part, start));
    } on FormatException {
      throw ProtocolException.malformed;
    }
  }
}

/// Writes the fields of a message.
class Writer {
  final _bytes = BytesBuilder();

  void _number(int value, int least, int most, int length) {
    if (value < least || value > most) throw ProtocolException.outOfRange;
    final data = ByteData(4);
    data.setInt32(0, value, Endian.little);
    _bytes.add(Uint8List.sublistView(data, 0, length));
  }

  void u8(int value) => _number(value, 0, 0xFF, 1);
  void u16(int value) => _number(value, 0, 0xFFFF, 2);
  void u32(int value) => _number(value, 0, 0xFFFFFFFF, 4);
  void i8(int value) => _number(value, -0x80, 0x7F, 1);
  void i16(int value) => _number(value, -0x8000, 0x7FFF, 2);
  void i32(int value) => _number(value, -0x80000000, 0x7FFFFFFF, 4);
  void flag(bool value) => u8(value ? 1 : 0);

  void bytes(List<int> value) {
    u16(value.length);
    // Dart would keep the lowest 8 bits of any other number.
    if (value.any((item) => item < 0 || item > 0xFF)) throw ProtocolException.outOfRange;
    _bytes.add(value);
  }

  void text(String value) {
    final part = utf8.encode(value);
    u8(part.length);
    _bytes.add(part);
  }

  Uint8List take() => _bytes.takeBytes();
}

/// A message of a schema.
abstract class Message {
  const Message();

  int get messageGroup;
  int get messageKind;

  /// The kind of the reply. 0 if this is no request.
  int get messageReply => 0;

  /// Whether doing it twice is the same as once. After [NoAnswer], send only such a request again by
  /// itself. For any other one, sync first and show the state.
  bool get mayRepeat => false;

  /// Whether every field is inside the limits of the schema.
  bool get isKept => true;

  void writeTo(Writer $to);

  void check() {
    if (!isKept) throw ProtocolException.outOfRange;
  }

  /// The whole message. The number is 0 if nobody asked.
  Uint8List toBytes(int number) {
    check();
    final to = Writer();
    to.u8(messageGroup);
    to.u8(messageKind);
    to.u16(number);
    writeTo(to);
    return to.take();
  }
}

class Header {
  const Header(this.group, this.kind, this.number);

  factory Header.read(Reader from) {
    final group = from.u8();
    final kind = from.u8();
    return Header(group, kind, from.u16());
  }

  final int group;
  final int kind;
  final int number;
}

const _firstFrame = 0x80;
const _lastIndex = 0x3F;

/// Cuts a message into frames. `room` is what one write holds, which is the ATT MTU less 3. Never let
/// a library split a write.
List<Uint8List> frames(Uint8List message, int room) {
  final size = room > 244 ? 244 : room;
  if (size < 20 || message.isEmpty) throw ArgumentError('no room, or no message');
  if (message.length > size - 3 + _lastIndex * (size - 1)) throw ProtocolException.tooLarge;
  final all = <Uint8List>[];
  var start = 0;
  while (start < message.length) {
    final head = all.isEmpty
        ? [_firstFrame, message.length & 0xFF, message.length >> 8]
        : [all.length];
    final left = message.length - start;
    final fits = size - head.length;
    final end = start + (left < fits ? left : fits);
    all.add(Uint8List.fromList([...head, ...Uint8List.sublistView(message, start, end)]));
    start = end;
  }
  return all;
}

/// Puts the frames of one characteristic together. Use one for each, and new ones after a break.
class Joiner {
  Uint8List _message = Uint8List(0);
  int _filled = 0;

  /// The index of the next frame. 0 between two messages.
  int _next = 0;

  /// The message, if this frame was the last one of it. A wrong frame drops what came before.
  Uint8List? add(Uint8List frame) {
    final next = _next;
    _next = 0;
    if (frame.isEmpty) return null;
    var start = 1;
    if (frame[0] == _firstFrame) {
      if (frame.length < 3) return null;
      final length = frame[1] | frame[2] << 8;
      if (length < headerLength || length > largestMessage) return null;
      _message = Uint8List(length);
      _filled = 0;
      start = 3;
    } else if (next == 0 || next > _lastIndex || frame[0] != next) {
      return null;
    }
    final end = _filled + frame.length - start;
    if (end == _filled || end > _message.length) return null;
    _message.setRange(_filled, end, frame, start);
    _filled = end;
    if (end == _message.length) return _message;
    _next = start == 3 ? 1 : next + 1;
    return null;
  }
}

/// What the generated functions send their requests with.
abstract class Client {
  /// The fields of the reply. Throws [RequestRefused] or [NoAnswer].
  Future<Reader> request(Message message);
}

class _Waiting {
  _Waiting(this.group);

  final int group;
  final answer = Completer<(int, Reader)?>();
}

/// The requests of one connection. It gives each a number, and finds its reply. The app sends Hello
/// first, as a request like any other.
class Session implements Client {
  Session(this._send, this._onMessage, {this.timeout = const Duration(seconds: 5)});

  /// Sends one message. It has to cut it into [frames], and to keep the order.
  final Future<void> Function(Uint8List message) _send;

  /// Gets every message that is no reply: changed state, telemetry, and the end of a lease.
  final void Function(Header header, Reader fields) _onMessage;

  final Duration timeout;

  /// The largest message that the device takes, from its Welcome.
  int largest = largestMessage;

  final _waiting = <int, _Waiting>{};
  int _last = 0;
  bool _closed = false;

  @override
  Future<Reader> request(Message message) async {
    if (_closed) throw const NoAnswer();
    do {
      _last = _last == 0xFFFF ? 1 : _last + 1;
    } while (_waiting.containsKey(_last));
    final number = _last;
    final bytes = message.toBytes(number);
    if (bytes.length > largest) throw ProtocolException.tooLarge;
    final waiting = _Waiting(message.messageGroup);
    _waiting[number] = waiting;
    try {
      await _send(bytes);
      final answer = await waiting.answer.future.timeout(timeout, onTimeout: () => null);
      if (answer == null) throw const NoAnswer();
      final (kind, fields) = answer;
      if (kind == 255) throw RequestRefused(fields.u8(), fields.u32());
      if (kind != message.messageReply) throw ProtocolException.malformed;
      return fields;
    } finally {
      _waiting.remove(number);
    }
  }

  /// Takes one message of the device.
  void receive(Uint8List message) {
    final from = Reader(message);
    final header = Header.read(from);
    final waiting = _waiting[header.number];
    if (header.number == 0) {
      _onMessage(header, from);
    } else if (waiting != null &&
        waiting.group == header.group &&
        !waiting.answer.isCompleted) {
      waiting.answer.complete((header.kind, from));
    }
  }

  /// The connection is gone, and with it every reply. A new connection needs a new session.
  void close() {
    _closed = true;
    for (final waiting in _waiting.values) {
      if (!waiting.answer.isCompleted) waiting.answer.complete(null);
    }
  }
}

/// A state record, with the number of its change.
abstract class StateRecord extends Message {
  const StateRecord();

  int get revision;
}

/// What a device is now, as far as the app knows. Keep one for each device, also while it is away, and
/// begin with a new one after an update of the app.
///
/// For each connection: give it every message that is no reply, call [sync] after the proof, and [lost]
/// when the connection ends.
class SyncedState {
  /// Takes the function of the generated code that reads a message, such as `readLampMessage`.
  SyncedState(this._read);

  final Message? Function(Header header, Reader fields) _read;
  final _records = <int, StateRecord>{};

  /// The kinds that came since the last [sync] began.
  final _seen = <int>{};
  int _start = 0;
  int _revision = 0;

  /// The revision of the last record since [sync] began.
  int _last = 0;

  /// Rises with each sync and each break, so that an old reply is not taken for a new one.
  int _round = 0;
  bool _current = false;

  /// False until the device has said that this is all. Until then, show the values as old.
  bool get isCurrent => _current;

  /// The record of this type, or null if the device has sent none.
  T? get<T extends StateRecord>() {
    for (final record in _records.values) {
      if (record is T) return record;
    }
    return null;
  }

  /// Takes a message that nobody asked for. False if it is no state, or a record that only a newer app
  /// knows. If it throws, a change is lost, so end the connection.
  bool receive(Header header, Reader fields) {
    if (header.group != 0x41) return false;
    final Message? record;
    try {
      record = _read(header, fields);
    } on ProtocolException {
      // The numbers to go on from stay behind the change that is lost.
      lost();
      rethrow;
    }
    if (record is! StateRecord) return false;
    _records[header.kind] = record;
    _seen.add(header.kind);
    _last = record.revision;
    if (_current) _revision = record.revision;
    return true;
  }

  /// Asks for everything that changed. Throws [RequestRefused] or [NoAnswer], and the values stay old.
  Future<void> sync(Client client) async {
    lost();
    final round = _round;
    _seen.clear();
    _last = 0;
    final fields = await client.request(Sync(start: _start, revision: _revision));
    final synced = Synced.read(fields);
    if (round != _round) return;
    if (synced.start != _start) {
      // The device has started again. What it did not send, it does not have.
      _records.removeWhere((kind, _) => !_seen.contains(kind));
    }
    _start = synced.start;
    // The reply arrives a little later than a change that was sent after it.
    _revision = _last > synced.revision ? _last : synced.revision;
    _current = true;
  }

  /// The connection is gone. The values stay, as old ones.
  void lost() {
    _round += 1;
    _current = false;
  }
}

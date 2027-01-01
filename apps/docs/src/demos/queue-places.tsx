import { useState } from 'react';
import { Action, Result } from '@/components/kit';

const places = 4;

export default function QueuePlaces() {
  const [items, setItems] = useState([21, 22]);
  const [next, setNext] = useState(23);
  const [news, setNews] = useState('Two samples are in the queue. The oldest one is first.');
  const send = () => {
    if (items.length === places) {
      setNews(`The queue is full. With Deadline::NOW, send returns Full(${next}), so the sample is not lost. With a later deadline, the thread would wait for a place.`);
      return;
    }
    setItems([...items, next]);
    setNews(`${next} is at the end of the queue.`);
    setNext(next + 1);
  };
  const receive = () => {
    if (!items.length) {
      setNews('The queue is empty. With Deadline::NOW, receive returns TimedOut. With a later deadline, the thread would wait for a sample.');
      return;
    }
    setItems(items.slice(1));
    setNews(`receive returns ${items[0]}, the oldest one.`);
  };
  return (
    <div className="grid gap-3">
      <ol className="au-queue">
        {Array.from({ length: places }, (_, index) => (
          <li key={index} data-full={items[index] !== undefined || undefined}>
            {items[index] ?? 'free'}
          </li>
        ))}
      </ol>
      <div className="flex flex-wrap gap-2">
        <Action onClick={send}>send</Action>
        <Action onClick={receive}>receive</Action>
      </div>
      <Result title={news} />
    </div>
  );
}

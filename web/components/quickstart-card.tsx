import Link from 'next/link';
import { Code2 } from 'lucide-react';
import { Card, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { languages } from '@/lib/quickstart-index';

export function QuickstartCard({ icon = false }: { icon?: boolean }) {
  return (
    <Card>
      <CardHeader>
        {icon && <Code2 className="size-5 text-muted-foreground" />}
        <CardTitle>Quickstart for your language</CardTitle>
        <CardDescription className="flex flex-wrap gap-x-3">
          {Object.entries(languages).map(([id, lang]) => (
            <Link key={id} href={`/learn/from/${id}`} className="py-1 underline underline-offset-4 hover:text-foreground">
              {lang.name}
            </Link>
          ))}
        </CardDescription>
      </CardHeader>
    </Card>
  );
}

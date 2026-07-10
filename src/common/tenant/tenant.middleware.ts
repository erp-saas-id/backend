import { Injectable, NestMiddleware, NotFoundException } from '@nestjs/common';
import { Request, Response, NextFunction } from 'express';
import { PrismaService } from '../../prisma.service';
import { TenantContext } from './tenant-context';

@Injectable()
export class TenantMiddleware implements NestMiddleware {
  constructor(private readonly prisma: PrismaService) {}

  async use(req: Request, res: Response, next: NextFunction) {
    const host = req.headers.host || '';
    const parts = host.split('.');

    const slug = parts[0];

    // System subdomains or IP addresses that bypass tenant context
    const isIp = /^[0-9.]+$/.test(slug);
    if (!slug || slug === 'localhost' || slug === 'www' || slug === 'api' || isIp) {
      return next();
    }

    // Lookup the tenant in the database (cast as any to bypass IDE stale type cache)
    const tenant = await (this.prisma as any).tenant.findUnique({
      where: { slug },
    });

    if (!tenant) {
      throw new NotFoundException(`Tenant with slug "${slug}" not found`);
    }

    // Run the request execution context under the resolved tenant_id
    TenantContext.run({ tenantId: tenant.id }, () => {
      next();
    });
  }
}

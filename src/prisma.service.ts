import { Injectable, OnModuleInit, OnModuleDestroy } from '@nestjs/common';
import { PrismaClient } from '@prisma/client';
import { PrismaPg } from '@prisma/adapter-pg';
import { Pool } from 'pg';
import 'dotenv/config';
import { TenantContext } from './common/tenant/tenant-context';

@Injectable()
export class PrismaService extends PrismaClient implements OnModuleInit, OnModuleDestroy {
  private pool: Pool;
  private adapter: PrismaPg;

  constructor() {
    const pool = new Pool({
      connectionString: process.env.DATABASE_URL,
    });
    const adapter = new PrismaPg(pool);

    // Pass the driver adapter to PrismaClient
    super({ adapter });

    this.pool = pool;
    this.adapter = adapter;
  }

  // Extended client to enforce PostgreSQL Row-Level Security (RLS) dynamically
  readonly rls = this.$extends({
    query: {
      $allOperations: async ({ args, query }) => {
        const tenantId = TenantContext.getTenantId();

        // If a tenant context is active for the current request, execute both the
        // set_config and the query inside a single transaction to ensure they share the same connection.
        if (tenantId) {
          const [, result] = await this.$transaction([
            this.$executeRawUnsafe(
              `SELECT set_config('app.current_tenant_id', '${tenantId}', true);`,
            ),
            query(args),
          ]);
          return result;
        }

        // If no tenant context is present (e.g. system-wide task or new tenant creation), execute normally
        return query(args);
      },
    },
  });

  async onModuleInit() {
    await this.$connect();
  }

  async onModuleDestroy() {
    await this.$disconnect();
    await this.pool.end();
  }
}

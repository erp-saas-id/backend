import { Test, TestingModule } from '@nestjs/testing';
import { PrismaClient } from '@prisma/client';
import { PrismaPg } from '@prisma/adapter-pg';
import { Pool } from 'pg';
import { PrismaService } from '../src/prisma.service';
import { TenantContext } from '../src/common/tenant/tenant-context';
import { AppModule } from '../src/app.module';

describe('Tenant Data Isolation (RLS)', () => {
  let prisma: PrismaService;
  let adminPrisma: PrismaClient;
  let adminPool: Pool;
  let moduleContext: TestingModule;

  beforeAll(async () => {
    moduleContext = await Test.createTestingModule({
      imports: [AppModule],
    }).compile();

    prisma = moduleContext.get<PrismaService>(PrismaService);

    // Initialize an admin client to perform RLS-bypassed setup/cleanup operations
    adminPool = new Pool({
      connectionString: process.env.MIGRATION_DATABASE_URL,
    });
    const adapter = new PrismaPg(adminPool);
    adminPrisma = new PrismaClient({ adapter });

    // Clean up test data using the admin client
    await adminPrisma.$executeRawUnsafe(`TRUNCATE TABLE users, tenants CASCADE;`);
  });

  afterAll(async () => {
    // Clean up test data using the admin client
    await adminPrisma.$executeRawUnsafe(`TRUNCATE TABLE users, tenants CASCADE;`);
    await adminPrisma.$disconnect();
    await adminPool.end();
    await prisma.$disconnect();
    await moduleContext.close();
  });

  it('should isolate data between different tenants', async () => {
    // 1. Create two test tenants (created via global PrismaClient since no tenantId is needed for Tenant model)
    const tenantA = await prisma.tenant.create({
      data: { name: 'Tenant A', slug: 'tenant-a' },
    });

    const tenantB = await prisma.tenant.create({
      data: { name: 'Tenant B', slug: 'tenant-b' },
    });

    // 2. Insert user under Tenant A context
    let userAId: string;
    await new Promise<void>((resolve, reject) => {
      TenantContext.run({ tenantId: tenantA.id }, async () => {
        try {
          const userA = await prisma.rls.user.create({
            data: {
              email: 'userA@example.com',
              name: 'User A',
              password: 'hashed-password',
              tenantId: tenantA.id,
            },
          });
          userAId = userA.id;
          resolve();
        } catch (error) {
          reject(error);
        }
      });
    });

    // 3. Insert user under Tenant B context
    let userBId: string;
    await new Promise<void>((resolve, reject) => {
      TenantContext.run({ tenantId: tenantB.id }, async () => {
        try {
          const userB = await prisma.rls.user.create({
            data: {
              email: 'userB@example.com',
              name: 'User B',
              password: 'hashed-password',
              tenantId: tenantB.id,
            },
          });
          userBId = userB.id;
          resolve();
        } catch (error) {
          reject(error);
        }
      });
    });

    // 4. Verify Tenant A can only see User A
    await new Promise<void>((resolve, reject) => {
      TenantContext.run({ tenantId: tenantA.id }, async () => {
        try {
          const users = await prisma.rls.user.findMany();
          expect(users.length).toBe(1);
          expect(users[0].id).toBe(userAId);
          expect(users[0].email).toBe('userA@example.com');
          resolve();
        } catch (error) {
          reject(error);
        }
      });
    });

    // 5. Verify Tenant B can only see User B
    await new Promise<void>((resolve, reject) => {
      TenantContext.run({ tenantId: tenantB.id }, async () => {
        try {
          const users = await prisma.rls.user.findMany();
          expect(users.length).toBe(1);
          expect(users[0].id).toBe(userBId);
          expect(users[0].email).toBe('userB@example.com');
          resolve();
        } catch (error) {
          reject(error);
        }
      });
    });

    // 6. Verify that querying without tenant context returns 0 rows due to FORCE RLS
    const usersNoContext = await prisma.rls.user.findMany();
    expect(usersNoContext.length).toBe(0);
  });
});

import { ConflictException, Injectable, UnauthorizedException } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import * as bcrypt from 'bcrypt';
import { PrismaService } from '../../prisma.service';
import { RedisService } from '../../common/redis/redis.service';
import { RegisterTenantDto } from './dto/register-tenant.dto';
import { LoginDto } from './dto/login.dto';

const DEFAULT_PERMISSIONS = [
  'inventory.create',
  'inventory.read',
  'inventory.update',
  'inventory.delete',
  'invoice.create',
  'invoice.read',
  'report.view',
];

@Injectable()
export class AuthService {
  constructor(
    private readonly prisma: PrismaService,
    private readonly redisService: RedisService,
    private readonly jwtService: JwtService,
  ) {}

  async register(dto: RegisterTenantDto) {
    // 1. Check if tenant slug already exists (global check, using base prisma client)
    const existingTenant = await this.prisma.tenant.findUnique({
      where: { slug: dto.tenantSlug },
    });
    if (existingTenant) {
      throw new ConflictException('Subdomain/Slug tenant sudah digunakan.');
    }

    // 2. Create the tenant
    const tenant = await this.prisma.tenant.create({
      data: {
        name: dto.tenantName,
        slug: dto.tenantSlug,
      },
    });

    // 3. Perform RLS-dependent operations in a transaction
    // Setting 'app.current_tenant_id' inside the transaction lets us insert records
    // for this tenant while RLS is active.
    await this.prisma.$transaction(async (tx) => {
      await tx.$executeRawUnsafe(`SET LOCAL app.current_tenant_id = '${tenant.id}';`);

      // A. Seed permissions (global, not tenant-scoped)
      // Upsert permissions so we don't duplicate system-wide configurations
      const permissionRecords = await Promise.all(
        DEFAULT_PERMISSIONS.map((name) =>
          tx.permission.upsert({
            where: { name },
            update: {},
            create: { name },
          }),
        ),
      );

      // B. Create the Owner role for the new tenant
      const ownerRole = await tx.role.create({
        data: {
          name: 'Owner',
          tenantId: tenant.id,
        },
      });

      // C. Map all default permissions to this Owner role
      await Promise.all(
        permissionRecords.map((perm) =>
          tx.rolePermission.create({
            data: {
              roleId: ownerRole.id,
              permissionId: perm.id,
              tenantId: tenant.id,
            },
          }),
        ),
      );

      // D. Hash admin password and create user
      const hashedPassword = await bcrypt.hash(dto.adminPassword, 10);
      const adminUser = await tx.user.create({
        data: {
          name: dto.adminName,
          email: dto.adminEmail.toLowerCase(),
          password: hashedPassword,
          tenantId: tenant.id,
        },
      });

      // E. Assign Owner role to admin user
      await tx.userRole.create({
        data: {
          userId: adminUser.id,
          roleId: ownerRole.id,
          tenantId: tenant.id,
        },
      });

      // F. Seed default Chart of Accounts (COA)
      const defaultCOA = [
        { code: '1001', name: 'Kas', type: 'Asset' },
        { code: '1002', name: 'Piutang Usaha', type: 'Asset' },
        { code: '1003', name: 'Persediaan', type: 'Asset' },
        { code: '4001', name: 'Pendapatan', type: 'Revenue' },
      ];

      await Promise.all(
        defaultCOA.map((coa) =>
          tx.account.create({
            data: {
              code: coa.code,
              name: coa.name,
              type: coa.type,
              tenantId: tenant.id,
            },
          }),
        ),
      );
    });

    return {
      tenantId: tenant.id,
      slug: tenant.slug,
      name: tenant.name,
    };
  }

  async login(dto: LoginDto, tenantId: string) {
    // 1. Query user inside the active tenant context using 'prisma.rls' client.
    // RLS will automatically restrict this query to only retrieve users belonging to tenantId.
    const user = await this.prisma.rls.user.findFirst({
      where: { email: dto.email.toLowerCase() },
    });

    if (!user) {
      throw new UnauthorizedException('Kredensial tidak valid.');
    }

    // 2. Validate password
    const isPasswordValid = await bcrypt.compare(dto.password, user.password);
    if (!isPasswordValid) {
      throw new UnauthorizedException('Kredensial tidak valid.');
    }

    // 3. Fetch user roles and permissions for token payload
    const userRoles = await this.prisma.rls.userRole.findMany({
      where: { userId: user.id },
      include: {
        role: {
          include: {
            rolePermissions: {
              include: {
                permission: true,
              },
            },
          },
        },
      },
    });

    const roles = userRoles.map((ur) => ur.role.name);
    const permissions = Array.from(
      new Set(userRoles.flatMap((ur) => ur.role.rolePermissions.map((rp) => rp.permission.name))),
    );

    // 4. Generate Tokens
    const payload = {
      sub: user.id,
      email: user.email,
      tenantId,
      roles,
      permissions,
    };

    const accessToken = this.jwtService.sign(payload, { expiresIn: '15m' });
    const refreshToken = this.jwtService.sign(payload, { expiresIn: '7d' });

    // 5. Save refresh token in Redis with a 7-day TTL
    await this.redisService.saveRefreshToken(user.id, refreshToken, 7 * 24 * 60 * 60);

    return {
      accessToken,
      refreshToken,
      user: {
        id: user.id,
        name: user.name,
        email: user.email,
        roles,
        permissions,
      },
    };
  }

  async logout(userId: string, refreshToken: string) {
    await this.redisService.deleteRefreshToken(userId, refreshToken);
  }

  async refresh(refreshToken: string) {
    try {
      const payload = this.jwtService.verify(refreshToken);
      const userId = payload.sub;

      // Check if refresh token is valid and exists in Redis (whitelist check)
      const isValid = await this.redisService.isRefreshTokenValid(userId, refreshToken);
      if (!isValid) {
        throw new UnauthorizedException('Refresh token tidak valid atau telah dicabut.');
      }

      // Generate new access token
      const newPayload = {
        sub: payload.sub,
        email: payload.email,
        tenantId: payload.tenantId,
        roles: payload.roles,
        permissions: payload.permissions,
      };

      const accessToken = this.jwtService.sign(newPayload, { expiresIn: '15m' });

      return { accessToken };
    } catch {
      throw new UnauthorizedException('Refresh token kedaluwarsa atau tidak valid.');
    }
  }
}

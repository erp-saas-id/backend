import { Controller, Get, UseGuards } from '@nestjs/common';
import { AppService } from './app.service';
import { JwtAuthGuard } from './common/guards/jwt-auth.guard';
import { RolesGuard } from './common/guards/roles.guard';
import { PermissionsGuard } from './common/guards/permissions.guard';
import { Roles } from './common/decorators/roles.decorator';
import { Permissions } from './common/decorators/permissions.decorator';

@Controller()
export class AppController {
  constructor(private readonly appService: AppService) {}

  @Get()
  getHello(): string {
    return this.appService.getHello();
  }

  @Get('test-owner')
  @UseGuards(JwtAuthGuard, RolesGuard)
  @Roles('Owner')
  getTestOwner() {
    return { success: true, message: 'Owner access granted' };
  }

  @Get('test-inventory-create')
  @UseGuards(JwtAuthGuard, PermissionsGuard)
  @Permissions('inventory.create')
  getTestInventoryCreate() {
    return { success: true, message: 'Inventory create permission granted' };
  }

  @Get('test-denied')
  @UseGuards(JwtAuthGuard, PermissionsGuard)
  @Permissions('nonexistent.permission')
  getTestDenied() {
    return { success: true };
  }
}
